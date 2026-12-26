"""scripts/host_fallback.sh: the hand-started build used when GitHub Actions is down.

docker, flock and ssh are replaced by small stubs on PATH, so nothing leaves the machine.
"""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parent.parent / "scripts" / "host_fallback.sh"

# Records each call; the node build step creates the site the way vite would.
DOCKER_STUB = """#!/usr/bin/env bash
echo "$*" >> "$CALLS"
case "$*" in
  *"npm run build"*)
    [ -z "${FAIL_BUILD:-}" ] || exit 1
    mkdir -p "$RUN_SRC/site/dist"
    echo ok > "$RUN_SRC/site/dist/index.html"
    [ -n "${NO_HEALTH:-}" ] || echo '{}' > "$RUN_SRC/site/dist/health.json" ;;
  *update_jobs.py*)
    [ -z "${KILL_RUN:-}" ] || kill -TERM "$PPID"
    [ -z "${FAIL_SCRAPE:-}" ] || exit 1 ;;
esac
"""


def _stub(directory: Path, name: str, body: str) -> None:
    path = directory / name
    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)


@pytest.fixture
def host(tmp_path: Path):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    _stub(bin_dir, "docker", DOCKER_STUB)
    _stub(bin_dir, "flock", '#!/usr/bin/env bash\n[ "$*" = "-n 9" ] || exit 64\nexit "${LOCK_HELD:-0}"\n')
    root = tmp_path / "root"
    calls = tmp_path / "calls"
    calls.touch()

    def run(run_id: str = "20260101T000000Z", mode: str = "full", recover: str = "0", **env: str):
        src = root / "runs" / run_id / "src"
        (src / "site" / "public").mkdir(parents=True)
        return subprocess.run(
            ["bash", str(SCRIPT), "__host", run_id, mode, recover],
            env={
                **os.environ,
                "PATH": f"{bin_dir}:{os.environ['PATH']}",
                "NGJ_FALLBACK_ROOT": str(root),
                "CALLS": str(calls),
                "RUN_SRC": str(src),
                **env,
            },
            capture_output=True,
            text=True,
            timeout=30,
        )

    run.root = root
    run.calls = calls
    return run


def _status(root: Path, run_id: str = "20260101T000000Z") -> str:
    return (root / "runs" / run_id / "status").read_text(encoding="utf-8").strip()


def test_full_run_scrapes_checks_builds_then_releases(host) -> None:
    result = host()

    assert result.returncode == 0, result.stderr
    calls = host.calls.read_text(encoding="utf-8")
    assert calls.index("update_jobs.py") < calls.index("check_integrity.py") < calls.index("npm run build")
    assert (host.root / "current" / "index.html").read_text(encoding="utf-8").strip() == "ok"
    assert _status(host.root) == "ok"


def test_site_only_run_uses_published_data_and_never_scrapes(host) -> None:
    result = host(mode="site-only")

    assert result.returncode == 0, result.stderr
    calls = host.calls.read_text(encoding="utf-8")
    assert "update_jobs.py" not in calls
    assert calls.index("fetch-data.mjs") < calls.index("check_integrity.py") < calls.index("npm run build")


@pytest.mark.parametrize("failure", ["FAIL_SCRAPE", "FAIL_BUILD", "NO_HEALTH"])
def test_failed_run_keeps_the_previous_release(host, failure: str) -> None:
    assert host().returncode == 0
    before = os.readlink(host.root / "current")

    result = host(run_id="20260102T000000Z", **{failure: "1"})

    assert result.returncode != 0
    assert os.readlink(host.root / "current") == before
    assert _status(host.root, "20260102T000000Z") == "failed"


def test_second_run_is_refused_while_one_holds_the_lock(host) -> None:
    result = host(LOCK_HELD="1")

    assert result.returncode != 0
    assert host.calls.read_text(encoding="utf-8") == ""
    assert _status(host.root) == "refused"


def test_interrupted_run_is_not_recorded_as_ok(host) -> None:
    result = host(KILL_RUN="1")

    assert result.returncode != 0
    assert _status(host.root) == "failed"
    assert not (host.root / "current").exists()


def test_containers_are_capped_and_unprivileged(host) -> None:
    assert host().returncode == 0

    lines = [line for line in host.calls.read_text(encoding="utf-8").splitlines() if line.startswith("run ")]
    assert lines
    for line in lines:
        for flag in ("--memory ", "--memory-swap ", "--cpus ", "--pids-limit ", "--cap-drop ALL", "no-new-privileges", "--user "):
            assert flag in line
        assert "--network ngj-fallback" in line
        assert "timeout -k 30s 35m" in line
        assert "--privileged" not in line
        assert line.count(" -v ") == 1
        assert f" -v {host.root}/runs/20260101T000000Z/src:/work " in line


def test_outage_recovery_is_off_unless_asked_for(host) -> None:
    host()
    assert "NGJ_RECOVER_OUTAGE=0" in host.calls.read_text(encoding="utf-8")
    host(run_id="20260102T000000Z", recover="1")
    assert "NGJ_RECOVER_OUTAGE=1" in host.calls.read_text(encoding="utf-8")


def test_old_releases_and_sources_are_pruned(host) -> None:
    for day in range(1, 5):
        assert host(run_id=f"2026010{day}T000000Z").returncode == 0

    releases = sorted(p.name for p in (host.root / "releases").iterdir())
    assert releases == ["20260103T000000Z", "20260104T000000Z"]
    assert not list((host.root / "runs").glob("*/src"))


def test_pruning_never_removes_the_release_just_published(host) -> None:
    for day in (3, 4, 2):  # the last run came from a machine with a slow clock
        assert host(run_id=f"2026010{day}T000000Z").returncode == 0

    assert os.readlink(host.root / "current") == "releases/20260102T000000Z"
    assert (host.root / "current" / "index.html").is_file()
    assert len(list((host.root / "releases").iterdir())) == 2


@pytest.mark.parametrize(
    ("options", "expected"),
    [([], "full 0"), (["--site-only"], "site-only 0"), (["--recover-outage"], "full 1")],
)
def test_start_sends_main_and_launches_a_detached_run(tmp_path: Path, options: list[str], expected: str) -> None:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    calls = tmp_path / "calls"
    _stub(bin_dir, "ssh", '#!/usr/bin/env bash\necho "$*" >> "$CALLS"\ncat > /dev/null\n')
    _stub(bin_dir, "git", '#!/usr/bin/env bash\necho "git $*" >> "$CALLS"\n')
    env = {
        **os.environ,
        "PATH": f"{bin_dir}:{os.environ['PATH']}",
        "CALLS": str(calls),
        "NGJ_FALLBACK_HOST": "box",
    }

    result = subprocess.run(
        ["/bin/bash", str(SCRIPT), "start", *options],
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=30,
    )

    assert result.returncode == 0, result.stderr
    lines = calls.read_text(encoding="utf-8").splitlines()
    assert any(line.startswith("git ") and line.endswith("archive origin/main") for line in lines)
    launch = lines[-1]
    assert launch.startswith("box nohup setsid bash ngj-fallback/runs/")
    assert f" {expected} > " in launch
    assert launch.endswith("2>&1 < /dev/null &")


@pytest.mark.parametrize("args", [["start"], ["status"]])
def test_host_must_be_named(args: list[str]) -> None:
    env = {k: v for k, v in os.environ.items() if k != "NGJ_FALLBACK_HOST"}
    result = subprocess.run(["bash", str(SCRIPT), *args], env=env, capture_output=True, text=True, timeout=30)
    assert result.returncode != 0
    assert "NGJ_FALLBACK_HOST" in result.stderr


def test_unknown_option_is_rejected() -> None:
    env = {**os.environ, "NGJ_FALLBACK_HOST": "nowhere.invalid"}
    result = subprocess.run(
        ["bash", str(SCRIPT), "start", "--allow-drop"], env=env, capture_output=True, text=True, timeout=30
    )
    assert result.returncode == 2
