"""Compare native Rust with scraper results and replay a local snapshot in a temporary directory."""

import json
import logging
import os
import subprocess
import sys
import tempfile
from datetime import datetime
from pathlib import Path
from threading import Lock
from typing import Any
from unittest.mock import patch

import requests
import yaml
from rules import TABLE, rules_text

import sync_readme_companies as companies
import sync_readme_counts as counts
import sync_readme_jobs as listings
from contracts import compute_job_id
from ngj import http
from ngj.dedup import deduplicate_jobs_with_stats
from ngj.enrich import enrich_job
from ngj.filters import (
    has_new_grad_signal,
    has_strong_new_grad_signal,
    has_track_signal,
    is_title_excluded,
    partition_jobs,
)
from ngj.outputs.jobs_json import build_full_descriptions, generate_extended_json, generate_jobs_json
from ngj.outputs.rss import feed_variants, render_rss_feed
from ngj.pipeline import plan_sources
from ngj.registry import configured_company_apis, source_registry
from ngj.settings import build_settings
from url_safety import filter_safe_jobs


def compare_readme(examples: Path, jobs_path: Path) -> None:
    """Compare every byte, including sponsor copy, using the snapshot clock."""
    original = Path("README.md").read_text(encoding="utf-8")
    payload = json.loads(jobs_path.read_bytes())
    now = counts.read_generated_at_from_jobs_json(jobs_path)
    updated = counts.apply_counts_to_readme(original, counts.read_counts_from_jobs_json(jobs_path))
    updated = counts.apply_last_updated_to_readme(updated, now)
    block = listings.render_category_listings(payload, now)
    updated = updated[:updated.index("<!-- CATEGORY-LISTINGS:START")] + block + updated[
        updated.index(listings.END_MARKER) + len(listings.END_MARKER):
    ]
    boards = companies.read_boards_from_config(yaml.safe_load(Path("config.yml").read_bytes()))
    updated = counts.apply_counts_to_readme(updated, companies.board_counts(boards))
    expected = companies.apply_companies_block(updated, companies.render_companies_block(boards))
    actual = subprocess.check_output([examples.parent / "ngj", "readme", jobs_path], input=original.encode()).decode()
    if actual != expected:
        line = next((i for i, pair in enumerate(zip(actual.splitlines(), expected.splitlines(), strict=False), 1)
                     if pair[0] != pair[1]), "end")
        raise ValueError(f"README differs at line {line}")
    sys.stderr.write("Entire README agrees with Python at the snapshot timestamp\n")


def compare_generation(examples: Path, data: Path) -> None:
    """Generate public rows from the same input, including dates and category totals."""
    published = json.loads((data / "jobs.json").read_text(encoding="utf-8"))
    extended = json.loads((data / "jobs-extended.json").read_text(encoding="utf-8"))
    now = datetime.fromisoformat(published["meta"]["generated_at"])
    jobs = filter_safe_jobs(published["jobs"])[0]
    near = filter_safe_jobs(extended["jobs"])[0]
    snapshot = {
        "generated_at": now.isoformat(),
        "jobs": jobs,
        "near_misses": near,
        "raw_source_counts": {"replay": len(jobs)},
    }
    with tempfile.TemporaryDirectory() as temp:
        output = Path(temp) / "stage"
        subprocess.run([examples.parent / "ngj", "stage", output], input=json.dumps(snapshot).encode(),
                       env={**os.environ, "NGJ_SITE_URL": ""}, check=True)
        compare_readme(examples, output / "jobs.json")
        for name, expected in (
            ("jobs.json", generate_jobs_json(jobs, now=now)),
            ("jobs-extended.json", generate_extended_json(near, now=now)),
        ):
            if json.loads((output / name).read_text(encoding="utf-8")) != expected:
                raise ValueError(f"Generated {name} differs from Python")
        curated = json.loads((output / "jobs.json").read_text(encoding="utf-8"))["jobs"]
        feeds = {"feed.xml": render_rss_feed(curated, now=now)}
        for variant in feed_variants(curated):
            feeds[variant.filename] = render_rss_feed(
                variant.jobs, now=now, title=variant.title, description=variant.description, filename=variant.filename
            )
        for filename, xml in feeds.items():
            if (output / filename).read_text(encoding="utf-8") != xml:
                raise ValueError(f"RSS differs in {filename}")
        sys.stderr.write(f"All {len(feeds)} RSS feeds agree\n")
        full = {
            key: value for shard in (output / "descriptions").glob("*.json")
            for key, value in json.loads(shard.read_text(encoding="utf-8")).items()
        }
        if full != build_full_descriptions(jobs):
            raise ValueError("Generated description text differs from Python")
        # Reuse the public files available after a Python deployment.
        (output / "jobs.json").unlink()
        (output / "raw_source_counts.json").unlink()
        index = json.loads((output / "jobs-index.json").read_text(encoding="utf-8"))
        index["jobs"][0]["first_seen"] = "2020-01-01T00:00:00Z"
        (output / "jobs-index.json").write_text(json.dumps(index), encoding="utf-8")
        health = {"total_jobs": len(index["jobs"]), "raw_source_counts": {"replay": 101}}
        (output / "health.json").write_text(json.dumps(health), encoding="utf-8")
        second = Path(temp) / "second"
        command = [examples.parent / "ngj", "stage", second, output]
        dropped = dict(snapshot, raw_source_counts={"replay": 0})
        blocked = subprocess.run(command, input=json.dumps(dropped), text=True, capture_output=True, check=False)
        if not blocked.returncode or "source replay returned 0 jobs" not in blocked.stderr or second.exists():
            raise ValueError(f"Expected collapse guard before writing files, got {blocked.stderr[:200]}")
        subprocess.run(command, input=json.dumps(snapshot), text=True, check=True)
        restored = json.loads((second / "jobs-index.json").read_text(encoding="utf-8"))
        if restored["jobs"] != index["jobs"]:
            raise ValueError("Previous index timestamps were not preserved")
    sys.stderr.write("Generated public jobs, near misses and description text agree\n")


def audit(examples: Path, corpus: dict[str, Any], config: dict[str, Any], published: list[dict[str, Any]]) -> None:
    fields = corpus["meta"]["fields"]
    jobs = [dict(zip(fields, row, strict=True), _row=i) for i, row in enumerate(corpus["rows"])]
    # Explore only stores the day. Midnight can put an otherwise eligible
    # role on the wrong side of the recency cutoff. Never supply a date
    # from another job or replace a different day in the source data.
    times = {(j["source"], j["url"]): j["posted_at"] for j in published
             if j.get("source") and j.get("url") and j.get("posted_at")}
    for row in jobs:
        stamp = times.get((row["source"], row["url"]))
        if stamp and stamp[:10] == row["posted_at"]:
            row["posted_at"] = stamp
    now = datetime.fromisoformat(corpus["meta"]["generated_at"])
    payload = {"jobs": jobs, "filtering": config, "now": now.isoformat()}
    report = json.loads(subprocess.check_output([examples / "audit"], input=json.dumps(payload).encode()))
    for row, actual in zip(jobs, report["ids"], strict=True):
        if compute_job_id(row) != actual:
            raise ValueError(f"Identity mismatch at row {row['_row']}")
    unique, stats = deduplicate_jobs_with_stats(jobs)
    if (report["kept"] != [row["_row"] for row in unique]
            or report["same_posting"] != stats.same_posting or report["cross_source"] != stats.cross_source):
        raise ValueError("Deduplication differs from Python")
    for label in ("worldwide", "regional"):
        settings = {"filtering": {**config, "worldwide": label == "worldwide"}}
        curated, near = partition_jobs(jobs, settings, now=now)
        expected = {"curated": [j["_row"] for j in curated],
                    "near": [[j["_row"], j["near_miss"]["reasons"]] for j in near]}
        for tier, indices in expected.items():
            actual = report[label][tier]
            if actual != indices:
                mismatches = [(a, b) for a, b in zip(actual, indices, strict=False) if a != b][:5]
                raise ValueError(f"{label} {tier}: expected {len(indices)}, got {len(actual)}, differing rows {mismatches}")
        sys.stderr.write(f"{label}: {len(jobs)} identities, {len(curated)} curated, {len(near)} near misses agree\n")


def compare_enrichment(examples: Path, data: Path) -> None:
    """Recompute all fields using the same public snippets on both sides."""
    rows = json.loads((data / "jobs.json").read_text(encoding="utf-8"))["jobs"]
    for row in rows:
        for key in ("id", "category", "company_tier", "flags", "is_closed"):
            row.pop(key, None)
        if (row.get("comp") or {}).get("source") == "posting":
            row.pop("comp")
    payload = "".join(json.dumps(row) + "\n" for row in rows)
    lines = subprocess.check_output([examples / "enrich"], input=payload.encode()).splitlines()
    for row, line in zip(rows, lines, strict=True):
        expected = enrich_job(row)
        actual = json.loads(line)
        if expected != actual:
            fields = [key for key in expected.keys() | actual.keys() if expected.get(key) != actual.get(key)]
            raise ValueError(f"Enrichment differs for {row.get('job_id')} in {fields}")
    sys.stderr.write(f"Enrichment agrees on {len(rows)} public snippets\n")


def compare_recording(payload: bytes) -> None:
    """Run both adapters against identical public responses without touching the network."""
    recording = json.loads(payload)
    source, name = recording["selector"].split(":", 1)
    config = recording["config"]
    if source in {"jobspy", "graphql"} or source not in source_registry(config):
        raise ValueError("Expected a configured public employer board or Google Careers")
    if source != "google":
        boards = config["apis"][source]["companies"]
        if len(boards) != 1 or boards[0]["name"] != name:
            raise ValueError("Each recording must configure exactly its selected employer")
    pending = recording["calls"]
    lock = Lock()

    def replay(url: str, **kwargs: Any) -> requests.Response:
        # Workday keywords can run in different orders. Bodies distinguish POSTs to the same URL.
        with lock:
            index = next((i for i, call in enumerate(pending)
                          if call["url"] == url and call["body"] == kwargs.get("json")), None)
            if index is None:
                raise AssertionError(f"{source}: no recorded response for this request")
            call = pending.pop(index)
        status = call.get("status", 200)
        if status not in (200, 404, 410):
            raise ValueError(f"{source}: unsupported recording status {status}")
        value = call["value"]
        response = requests.Response()
        response.status_code, response.url, response.encoding = status, url, "utf-8"
        response._content = (value if isinstance(value, str) else json.dumps(value)).encode()
        return response

    with (
        patch.object(requests.Session, "send", side_effect=AssertionError("Network disabled for replay")),
        # Record only public job data. Session bootstrap and cookies are never replayed.
        patch("ngj.sources.workday.get_workday_csrf_token", return_value=""),
        patch.object(http, "limited_get", replay),
        patch.object(http, "limited_post", replay),
    ):
        result = plan_sources(config, build_settings(config, env={}))[source]()
    if pending or result.errors or not result.jobs:
        raise ValueError(f"{source}: incomplete replay, {len(pending)} unused responses, {len(result.errors)} errors")
    jobs, _ = deduplicate_jobs_with_stats(result.jobs)
    expected = [dict(job, job_id=compute_job_id(job)) for job in jobs]
    actual = json.loads(subprocess.check_output(["rust/target/release/examples/board", "--replay"], input=payload))
    if actual["raw_count"] != result.raw_count or actual["jobs"] != expected:
        raise ValueError(f"{source}: raw counts or normalized jobs differ")
    sys.stderr.write(f"{source}:{name}: {result.raw_count} raw and {len(jobs)} unique postings agree\n")


def main() -> None:
    if sys.argv[1:2] in (["--recordings"], ["--live"]):
        if len(sys.argv) < 3:
            raise ValueError("Supply a recording path or a public provider:company selector")
        failures = 0
        for arg in sys.argv[2:]:
            try:
                if sys.argv[1] == "--live":
                    payload = subprocess.check_output(["rust/target/release/examples/board", "--capture", arg])
                else:
                    payload = Path(arg).read_bytes()
                compare_recording(payload)
            except (AssertionError, ValueError, subprocess.CalledProcessError) as exc:
                failures += 1
                sys.stderr.write(f"{arg}: comparison failed: {exc}\n")
        if failures:
            raise SystemExit(1)
        return
    if len(sys.argv) == 3 and sys.argv[1] == "--readme":
        compare_readme(Path("rust/target/release/examples"), Path(sys.argv[2]))
        return
    if TABLE.read_text(encoding="utf-8") != rules_text():
        raise ValueError("Rules changed. Refresh with PYTHONPATH=scripts .venv/bin/python rust/rules.py")
    logging.getLogger("ngj.dates").setLevel(logging.ERROR)
    settings = yaml.safe_load(Path("config.yml").read_text(encoding="utf-8"))
    registry = source_registry(settings)
    plan = json.loads(subprocess.check_output(["rust/target/release/ngj", "plan"]))
    if (plan["sources"] != list(registry) or plan["company_apis"] != configured_company_apis(registry)
            or plan["units"] != {name: spec.unit_count for name, spec in registry.items()}):
        raise ValueError("Rust source selection or configured board counts differ from Python")
    sys.stderr.write(f"Source registry agrees on {len(registry)} providers and {plan['company_apis']} boards\n")
    config = settings["filtering"]
    data = Path(sys.argv[1])
    published = json.loads((data / "jobs-index.json").read_text(encoding="utf-8"))
    excluded = [job["title"] for job in published["jobs"]
                if is_title_excluded(job["title"], config["exclusion_signals"])]
    if excluded:
        raise ValueError(f"Published titles newly excluded by config: {excluded[:10]}")
    corpus = json.loads((data / "corpus-index.json").read_text(encoding="utf-8"))
    column = corpus["meta"]["fields"].index("title")
    titles = sorted({row[column] for row in corpus["rows"]})
    batch: dict[str, Any] = {"titles": titles}
    for key, check in (
        ("new_grad", has_new_grad_signal),
        ("level", has_new_grad_signal),
        ("strong_new_grad", has_strong_new_grad_signal),
        ("track", has_track_signal),
        ("exclusion", is_title_excluded),
        ("internship", is_title_excluded),
    ):
        terms = config[f"{key}_signals"]
        batch[key] = {"terms": terms, "matches": [check(title, terms) for title in titles]}
    examples = Path("rust/target/release/examples")
    subprocess.run([examples / "compare"], input=json.dumps(batch), text=True, check=True)
    extended = json.loads((data / "jobs-extended.json").read_bytes())
    audit(examples, corpus, config, published["jobs"] + extended["jobs"])
    compare_enrichment(examples, data)
    compare_generation(examples, data)
    with tempfile.TemporaryDirectory() as temp:
        subprocess.run([examples / "replay", data, Path(temp) / "artifacts"], check=True)


if __name__ == "__main__":
    main()
