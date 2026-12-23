#!/usr/bin/env python3
"""Behavioral tests for the persist job's commit/push step in update-jobs.yml.

The step's shell script is extracted from the workflow and run against real
throwaway git repositories (a bare "origin", a shallow "runner" checkout and an
"upstream" clone that races it), so these tests exercise the exact code that
runs in CI.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys

import pytest
import yaml

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "update-jobs.yml"
STEP_NAME = "Commit and push changes"

pytestmark = pytest.mark.skipif(
    shutil.which("git") is None or shutil.which("bash") is None,
    reason="requires git and bash",
)


def _commit_step_script() -> str:
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    steps = workflow["jobs"]["persist"]["steps"]
    return next(s["run"] for s in steps if s.get("name") == STEP_NAME)


def _env(tmp_path: pathlib.Path) -> dict:
    # Isolate from the developer's git config (signing, hooks, templates) and
    # expose the running interpreter as `python`, as setup-python does in CI.
    bindir = tmp_path / "bin"
    bindir.mkdir(exist_ok=True)
    for name in ("python", "python3"):
        link = bindir / name
        if not link.exists():
            link.symlink_to(sys.executable)
    env = dict(os.environ)
    env.update(
        {
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.com",
            "PATH": f"{bindir}{os.pathsep}{env.get('PATH', '')}",
        }
    )
    return env


def _git(cwd, env, *args, check=True):
    return subprocess.run(
        ["git", *args], cwd=cwd, env=env, check=check, capture_output=True, text=True
    )


def _write_site(repo: pathlib.Path, history_payload: dict) -> None:
    """Write the persistent state the persist job commits (README + history)."""
    data = repo / "data"
    data.mkdir(parents=True, exist_ok=True)
    (data / "market-history.json").write_text(json.dumps(history_payload, indent=2) + "\n")
    (repo / "README.md").write_text(f"# Jobs ({len(history_payload['snapshots'])} snapshots)\n")


@pytest.fixture
def repos(tmp_path):
    env = _env(tmp_path)
    origin = tmp_path / "origin.git"
    _git(tmp_path, env, "init", "--bare", "-b", "main", str(origin))

    seed = tmp_path / "seed"
    _git(tmp_path, env, "init", "-b", "main", str(seed))
    _write_site(seed, {"snapshots": ["a", "b", "c"]})
    _git(seed, env, "add", "-A")
    _git(seed, env, "commit", "-m", "seed")
    _git(seed, env, "remote", "add", "origin", origin.as_uri())
    _git(seed, env, "push", "origin", "main")

    # Shallow checkout, as actions/checkout does with fetch-depth: 1.
    runner = tmp_path / "runner"
    _git(tmp_path, env, "clone", "--depth", "1", "-b", "main", origin.as_uri(), str(runner))
    upstream = tmp_path / "upstream"
    _git(tmp_path, env, "clone", "-b", "main", origin.as_uri(), str(upstream))
    return env, origin, runner, upstream


def _run_step(runner, env):
    # GitHub runs `run:` blocks with `bash -e {0}`.
    return subprocess.run(
        ["bash", "-e", "-c", _commit_step_script()],
        cwd=runner,
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
    )


def _origin_file(origin, env, path):
    return _git(origin, env, "show", f"main:{path}").stdout


def _origin_log(origin, env):
    return _git(origin, env, "log", "--format=%s", "main").stdout.splitlines()


def test_pushes_when_upstream_advanced_without_conflict(repos):
    env, origin, runner, upstream = repos
    (upstream / "CONTRIBUTING.md").write_text("hi\n")
    _git(upstream, env, "add", "CONTRIBUTING.md")
    _git(upstream, env, "commit", "-m", "docs: unrelated upstream change")
    _git(upstream, env, "push", "origin", "main")

    _write_site(runner, {"snapshots": ["fresh"]})
    result = _run_step(runner, env)

    assert result.returncode == 0, result.stdout + result.stderr
    log = _origin_log(origin, env)
    assert log[0] == "🤖 Update job listings [skip ci]"
    assert "docs: unrelated upstream change" in log
    assert json.loads(_origin_file(origin, env, "data/market-history.json")) == {"snapshots": ["fresh"]}


def test_conflicting_upstream_change_fails_without_pushing_markers(repos):
    env, origin, runner, upstream = repos
    (upstream / "data" / "market-history.json").write_text(json.dumps({"snapshots": ["upstream"]}, indent=2) + "\n")
    _git(upstream, env, "commit", "-am", "manual history edit")
    _git(upstream, env, "push", "origin", "main")
    before = _git(origin, env, "rev-parse", "main").stdout

    _write_site(runner, {"snapshots": ["fresh"]})
    result = _run_step(runner, env)

    assert result.returncode != 0, result.stdout + result.stderr
    assert _git(origin, env, "rev-parse", "main").stdout == before
    assert "<<<<<<<" not in _origin_file(origin, env, "data/market-history.json")
    # The runner is left clean: no half-finished rebase, no unmerged paths.
    assert not (runner / ".git" / "rebase-merge").exists()
    assert _git(runner, env, "diff", "--name-only", "--diff-filter=U").stdout == ""


def test_no_changes_is_a_successful_noop(repos):
    env, origin, runner, _ = repos
    before = _git(origin, env, "rev-parse", "main").stdout

    result = _run_step(runner, env)

    assert result.returncode == 0, result.stdout + result.stderr
    assert "No changes to commit" in result.stdout
    assert _git(origin, env, "rev-parse", "main").stdout == before


def test_invalid_generated_json_is_never_pushed(repos):
    env, origin, runner, _ = repos
    before = _git(origin, env, "rev-parse", "main").stdout
    _write_site(runner, {"snapshots": ["fresh"]})
    (runner / "data" / "market-history.json").write_text('{"truncated": \n')

    result = _run_step(runner, env)

    assert result.returncode != 0
    assert _git(origin, env, "rev-parse", "main").stdout == before


def test_conflict_markers_are_never_pushed(repos):
    env, origin, runner, _ = repos
    before = _git(origin, env, "rev-parse", "main").stdout
    _write_site(runner, {"snapshots": ["fresh"]})
    (runner / "README.md").write_text("<<<<<<< Updated upstream\n# Jobs\n=======\n>>>>>>> Stash\n")

    result = _run_step(runner, env)

    assert result.returncode != 0
    assert _git(origin, env, "rev-parse", "main").stdout == before


def test_step_does_not_use_autostash():
    # `git pull --autostash` exits 0 even when re-applying the stash conflicts,
    # which is how conflict markers used to get committed.
    code = [ln for ln in _commit_step_script().splitlines() if not ln.lstrip().startswith("#")]
    assert not any("--autostash" in ln for ln in code)


def test_persist_job_pushes_with_the_deploy_key_not_the_token():
    """main requires status checks; only the deploy key is a ruleset bypass actor.

    The GITHUB_TOKEN (github-actions app) cannot be a bypass actor on a personal
    repository, so the persist job must check out (and therefore push) over SSH
    with the write deploy key, and its token stays read-only.
    """
    job = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"]["persist"]
    assert job["permissions"] == {"contents": "read"}
    checkout = next(s for s in job["steps"] if "actions/checkout@" in s.get("uses", ""))
    assert checkout["with"]["ssh-key"] == "${{ secrets.PERSIST_DEPLOY_KEY }}"


# --- Runs queued behind another run's save (2026-10-14, run 38611478905) ------
#
# Runs of update-jobs.yml never overlap (concurrency group), but one can wait in
# the queue while the run ahead of it saves README.md + history to main. The
# queued run used to scrape from, and commit on top of, its *trigger* commit,
# which by then was behind main, so its rebase always conflicted with the save
# ahead of it on the same generated lines and nothing was pushed.

def _job_checkout(job_name: str) -> dict:
    job = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"][job_name]
    return next(s for s in job["steps"] if "actions/checkout@" in s.get("uses", ""))


def test_scrape_starts_from_the_current_tip_of_main():
    ref = _job_checkout("scrape")["with"].get("ref", "")
    assert "'main'" in ref and "refs/heads/main" in ref, ref


def test_scrape_publishes_the_commit_it_started_from():
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    scrape = workflow["jobs"]["scrape"]
    assert scrape["outputs"]["base_sha"] == "${{ steps.base.outputs.sha }}"
    step = next(s for s in scrape["steps"] if s.get("id") == "base")
    assert "git rev-parse HEAD" in step["run"] and "$GITHUB_OUTPUT" in step["run"]


def test_persist_commits_on_top_of_the_scrape_base():
    assert _job_checkout("persist")["with"]["ref"] == "${{ needs.scrape.outputs.base_sha }}"


def test_a_run_queued_behind_another_save_pushes_when_it_starts_from_that_save(repos, tmp_path):
    env, origin, runner, upstream = repos
    # The run ahead in the queue saves its generated files to main.
    _write_site(upstream, {"snapshots": ["a", "b", "c", "ahead"]})
    _git(upstream, env, "commit", "-am", "🤖 Update job listings [skip ci]")
    _git(upstream, env, "push", "origin", "main")

    # Old behaviour: the queued run's checkout predates that save -> conflict, nothing pushed.
    _write_site(runner, {"snapshots": ["a", "b", "c", "queued"]})
    assert _run_step(runner, env).returncode != 0

    # Fixed behaviour: the queued run starts from the tip of main (which includes the save).
    fresh = tmp_path / "fresh"
    _git(tmp_path, env, "clone", "--depth", "1", "-b", "main", origin.as_uri(), str(fresh))
    _write_site(fresh, {"snapshots": ["a", "b", "c", "ahead", "queued"]})
    result = _run_step(fresh, env)
    assert result.returncode == 0, result.stdout + result.stderr
    assert json.loads(_origin_file(origin, env, "data/market-history.json"))["snapshots"][-1] == "queued"


def test_site_only_rebuild_requires_explicit_dispatch_and_never_persists() -> None:
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    # PyYAML interprets the unquoted workflow key "on" as True.
    option = workflow[True]["workflow_dispatch"]["inputs"]["site_only"]
    assert option["type"] == "boolean" and option["default"] is False
    jobs = workflow["jobs"]
    steps = {step["name"]: step for step in jobs["scrape"]["steps"]}
    assert steps["Run job scraper"]["if"] == "${{ !inputs.site_only }}"
    assert steps["Download published job data"]["if"] == "inputs.site_only"
    assert "if" not in steps["Verify published artifacts"]
    assert steps["Upload persistent state"]["if"] == "${{ !inputs.site_only }}"
    assert "!inputs.site_only" in jobs["persist"]["if"]
    assert jobs["deploy"]["if"] == "github.ref == 'refs/heads/main'"


def test_hybrid_build_requires_opt_in_and_verifies_the_uploaded_directory() -> None:
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    option = workflow[True]["workflow_dispatch"]["inputs"]["hybrid_site"]
    assert option["type"] == "boolean" and option["default"] is False
    steps = {s["name"]: s for s in workflow["jobs"]["scrape"]["steps"]}
    assert steps["Build site"]["if"] == "${{ !inputs.hybrid_site }}"
    hybrid = steps["Build and verify hybrid site"]
    assert hybrid["if"] == "inputs.hybrid_site"
    assert not hybrid.get("continue-on-error")
    pages = steps["Upload Pages artifact"]
    assert "make rust-release" in hybrid["run"]
    assert f'RUST_DIST={pages["with"]["path"]}' in hybrid["run"]
    assert list(steps).index("Build and verify hybrid site") < list(steps).index("Upload Pages artifact")
    assert "if" not in steps["Verify published artifacts"]
    assert "if" not in steps["Install site dependencies"]


def test_live_board_comparison_is_a_read_only_manual_ci_check() -> None:
    ci = yaml.safe_load(WORKFLOW.with_name("ci.yml").read_text(encoding="utf-8"))
    option = ci[True]["workflow_dispatch"]["inputs"]["verify_providers"]
    assert option["type"] == "boolean" and option["default"] is False
    job = ci["jobs"]["rust"]
    assert job.get("permissions", ci["permissions"]) == {"contents": "read"}
    step, = (s for s in job["steps"] if "make rust-providers" in s.get("run", ""))
    assert step["if"] == "github.event_name == 'workflow_dispatch' && inputs.verify_providers"
    assert not step.get("continue-on-error")
    assert all("deploy-pages" not in s.get("uses", "") for s in job["steps"])


def test_outage_recovery_requires_manual_dispatch() -> None:
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    option = workflow[True]["workflow_dispatch"]["inputs"]["recover_outage"]
    assert option["type"] == "boolean" and option["default"] is False
    steps = workflow["jobs"]["scrape"]["steps"]
    scraper = next(step for step in steps if step.get("name") == "Run job scraper")
    assert scraper["env"]["NGJ_RECOVER_OUTAGE"] == "${{ inputs.recover_outage && '1' || '0' }}"
