"""Records what pytest writes for the projects in `projects/`, and what `buddy run test-failures` says about it.

    uv run --no-project tests/pytest_output/record.py              # all outputs, then all answers
    uv run --no-project tests/pytest_output/record.py failures     # only these outputs, then all answers
    uv run --no-project tests/pytest_output/record.py --answers    # only the answers, with target/debug/buddy

See the README beside it. No test and no CI job runs this.
"""

import argparse
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUDDY = HERE.parents[1] / "target/debug/buddy"
PYTHON = "3.13"
NEWEST = "9.2.0"
XDIST = "3.9.0"
TWICE = {"TWICE": "1"}
# pytest-cov and coverage, the newest and older ones with an older pytest.
COV = ("7.1.0", "7.18.0")
OLD_COV = ("4.1.0", "7.6.0")
GOOD = "tests/test_good.py"
BAD = "tests/test_bad.py"
FILES = ("term", "html", "xml", "json", "lcov")
SLOW_AND_90 = ("--cov-fail-under=90", "--durations=2", "-vv")

# The name of the output, the project, the arguments of pytest, more variables of the environment, and the version of
# pytest if it is not the newest.
CASES: list[tuple[str, str, list[str], dict[str, str], str]] = [
    ("pass", "calm", [], {}, NEWEST),
    ("pass_quiet", "calm", ["-q"], {}, NEWEST),
    ("pass_quiet_twice", "calm", ["-qq"], {}, NEWEST),
    ("pass_verbose", "calm", ["-v"], {}, NEWEST),
    ("pass_verbose_twice", "calm", ["-vv"], {}, NEWEST),
    ("pass_no_header", "calm", ["--no-header"], {}, NEWEST),
    ("pass_reasons", "calm", ["-ra"], {}, NEWEST),
    ("pass_all_reasons", "calm", ["-rA"], {}, NEWEST),
    ("pass_color", "calm", ["--color=yes", "-v"], {}, NEWEST),
    ("pass_no_capture", "calm", ["-s"], {}, NEWEST),
    ("pass_plain", "plain", [], {}, NEWEST),
    ("pass_plain_no_capture", "plain", ["-s"], {}, NEWEST),
    ("pass_durations", "plain", ["--durations=3", "-vv"], {}, NEWEST),
    ("pass_deselected", "calm", ["-k", "ripe or sum"], {}, NEWEST),
    ("pass_awkward", "awkward", ["-ra"], {}, NEWEST),
    ("pass_awkward_verbose", "awkward", ["-v"], {}, NEWEST),
    ("pass_warnings", "loud", [], {}, NEWEST),
    ("pass_configured", "configured", [], {}, NEWEST),
    ("pass_wide", "wide", [], {}, NEWEST),
    ("pass_wide_quiet", "wide", ["-q"], {}, NEWEST),
    ("pass_count", "wide", ["-o", "console_output_style=count"], {}, NEWEST),
    ("pass_classic", "plain", ["-o", "console_output_style=classic"], {}, NEWEST),
    ("pass_fake", "fake_pass", [], {}, NEWEST),
    ("pass_fake_no_capture", "fake_pass", ["-s"], {}, NEWEST),
    ("pass_doctests", "documented", ["--doctest-modules", "-k", "double"], {}, NEWEST),
    ("pass_subtests", "parted", ["-k", "good or whole"], {}, NEWEST),
    ("pass_subtests_verbose", "parted", ["-v", "-k", "good or whole"], {}, NEWEST),
    ("pass_eight", "calm", ["-ra"], {}, "8.4.2"),
    ("pass_seven", "calm", ["-ra"], {}, "7.4.4"),
    ("pass_xdist", "calm", ["-n", "2"], {}, NEWEST),
    ("pass_xdist_verbose", "calm", ["-n", "2", "-v"], {}, NEWEST),
    ("pass_xdist_quiet", "calm", ["-n", "2", "-q"], {}, NEWEST),
    ("pass_junit", "calm", ["--junitxml=report.xml", "-ra"], {}, NEWEST),
    ("pass_junit_quiet", "calm", ["--junitxml=report.xml", "-q"], {}, NEWEST),
    ("failures_junit", "small", ["--junitxml=report.xml"], {}, NEWEST),
    ("pass_junit_eight", "calm", ["--junitxml=report.xml"], {}, "8.4.2"),
    ("pass_ci", "calm", ["-ra"], {"CI": "true"}, NEWEST),
    ("pass_last_failed", "calm", ["--lf"], {}, NEWEST),
    # With an environment that uv makes for the project.
    ("pass_uv", "managed", [], {}, "of the project"),
    ("cov", "covered", [GOOD, "--cov=fruit"], {}, NEWEST),
    ("cov_missing", "covered", [GOOD, "--cov=fruit", "--cov-report=term-missing"], {}, NEWEST),
    ("cov_quiet", "covered", [GOOD, "--cov=fruit", "-q"], {}, NEWEST),
    ("cov_verbose", "covered", [GOOD, "--cov=fruit", "-v", "-ra"], {}, NEWEST),
    ("cov_silent", "covered", [GOOD, "--cov=fruit", "--cov-report="], {}, NEWEST),
    ("cov_branch", "covered", [GOOD, "--cov=fruit", "--cov-branch", "--cov-report=term-missing"], {}, NEWEST),
    ("cov_skip_covered", "covered", [GOOD, "--cov=fruit", "--cov-report=term:skip-covered"], {}, NEWEST),
    ("cov_precision", "covered", [GOOD, "--cov=fruit", "--cov-precision=2"], {}, NEWEST),
    ("cov_files", "covered", [GOOD, "--cov=fruit", *(f"--cov-report={k}" for k in FILES)], {}, NEWEST),
    ("cov_met", "covered", ["tests/test_all.py", "--cov=fruit", "--cov-fail-under=80"], {}, NEWEST),
    ("cov_met_silent", "covered", [GOOD, "--cov=fruit", "--cov-report=", "--cov-fail-under=20"], {}, NEWEST),
    ("cov_not_met", "covered", [GOOD, "--cov=fruit", "--cov-fail-under=90"], {}, NEWEST),
    ("cov_not_met_quiet", "covered", [GOOD, "--cov=fruit", "--cov-fail-under=90", "-q"], {}, NEWEST),
    ("cov_not_met_silent", "covered", [GOOD, "--cov=fruit", "--cov-report=", "--cov-fail-under=90"], {}, NEWEST),
    ("cov_not_met_precise", "covered", [GOOD, "--cov=fruit", "--cov-fail-under=99.5"], {}, NEWEST),
    ("cov_not_met_and_failed", "covered", [GOOD, BAD, "--cov=fruit", "--cov-fail-under=90"], {}, NEWEST),
    ("cov_not_met_xdist", "covered", [GOOD, "--cov=fruit", "--cov-fail-under=90", "-n", "2"], {}, NEWEST),
    ("cov_xdist", "covered", [GOOD, "--cov=fruit", "-n", "2"], {}, NEWEST),
    ("cov_failed", "covered", [GOOD, BAD, "--cov=fruit"], {}, NEWEST),
    ("cov_failed_no_report", "covered", [GOOD, BAD, "--cov=fruit", "--no-cov-on-fail"], {}, NEWEST),
    ("cov_not_collected", "covered", [GOOD, "tests/test_torn.py", "--cov=fruit"], {}, NEWEST),
    ("cov_no_data", "covered", [GOOD, "--cov=nothing_here"], {}, NEWEST),
    ("cov_no_data_not_met", "covered", [GOOD, "--cov=nothing_here", "--cov-fail-under=90"], {}, NEWEST),
    ("cov_off", "covered", [GOOD, "--cov=fruit", "--no-cov"], {}, NEWEST),
    ("cov_unused", "covered", [GOOD], {"PLUGIN": "cov"}, NEWEST),
    ("cov_old", "covered", [GOOD, "--cov=fruit"], {}, "8.4.2"),
    ("cov_old_quiet", "covered", [GOOD, "--cov=fruit", "-q"], {}, "8.4.2"),
    ("cov_old_xdist", "covered", [GOOD, "--cov=fruit", "-n", "2"], {}, "8.4.2"),
    ("cov_old_met", "covered", ["tests/test_all.py", "--cov=fruit", "--cov-fail-under=80"], {}, "8.4.2"),
    ("cov_old_not_met", "covered", [GOOD, "--cov=fruit", "--cov-fail-under=90"], {}, "8.4.2"),
    ("cov_old_not_met_silent", "covered", [GOOD, "--cov=fruit", "--cov-report=", "--cov-fail-under=90"], {}, "8.4.2"),
    ("cov_old_failed", "covered", [GOOD, BAD, "--cov=fruit"], {}, "8.4.2"),
    ("cov_old_no_data", "covered", [GOOD, "--cov=nothing_here"], {}, "8.4.2"),
    ("pass_xdist_skipped_file", "mixed", ["-n", "2"], {}, NEWEST),
    ("pass_xdist_skipped_file_quiet", "mixed", ["-n", "2", "-q"], {}, NEWEST),
    ("pass_skipped_file", "mixed", ["-rs"], {}, NEWEST),
    ("pass_skipped_file_quiet", "mixed", ["-q"], {}, NEWEST),
    ("pass_subtests_quiet", "parted", ["-q", "-k", "good or whole"], {}, NEWEST),
    ("pass_times", "plain", ["-o", "console_output_style=times"], {}, NEWEST),
    ("pass_setup_show", "calm", ["--setup-show", "-k", "ripe"], {}, NEWEST),
    ("pass_stepwise", "plain", ["--stepwise"], {}, NEWEST),
    ("stops_in_the_last", "stops_late", ["test_last.py"], {}, NEWEST),
    ("stops_in_the_last_quiet", "stops_late", ["test_last.py", "-q"], {}, NEWEST),
    ("stops_before_others_quiet", "stops_late", ["-q"], {}, NEWEST),
    ("stops_after_all", "stops_after", [], {}, NEWEST),
    ("stops_after_all_quiet", "stops_after", ["-q"], {}, NEWEST),
    ("stops_after_all_verbose", "stops_after", ["-v"], {}, NEWEST),
    ("cov_durations", "covered", [GOOD, "--cov=fruit", "--durations=2"], {}, NEWEST),
    ("cov_not_met_durations", "covered", [GOOD, "--cov=fruit", *SLOW_AND_90], {}, NEWEST),
    ("cov_not_met_and_failed_durations", "covered", [GOOD, BAD, "--cov=fruit", *SLOW_AND_90], {}, NEWEST),
    ("cov_old_durations", "covered", [GOOD, "--cov=fruit", "--durations=2"], {}, "8.4.2"),
    ("cov_old_not_met_durations", "covered", [GOOD, "--cov=fruit", *SLOW_AND_90], {}, "8.4.2"),
    ("cov_old_not_met_and_failed_durations", "covered", [GOOD, BAD, "--cov=fruit", *SLOW_AND_90], {}, "8.4.2"),
    ("inner", "inner", [], {}, NEWEST),
    ("inner_quiet", "inner", ["-q"], {}, NEWEST),
    ("inner_no_list", "inner", ["-rN"], {}, NEWEST),
    ("inner_quiet_twice", "inner", ["-qq"], {}, NEWEST),
    ("inner_verbose_twice", "inner", ["-vv"], {}, NEWEST),
    ("subtests_quiet", "parted", ["-q"], {}, NEWEST),
    ("late_exit_code", "late", [], {}, NEWEST),
    ("after_the_end", "noisy_exit", [], {}, NEWEST),
    ("all_skipped", "skipped", [], {}, NEWEST),
    ("nothing_collected", "empty", [], {}, NEWEST),
    ("nothing_collected_quiet", "empty", ["-q"], {}, NEWEST),
    ("nothing_selected", "calm", ["-k", "nothing"], {}, NEWEST),
    ("collect_only", "calm", ["--collect-only"], {}, NEWEST),
    ("collect_only_quiet", "calm", ["--collect-only", "-q"], {}, NEWEST),
    ("usage", "calm", ["--no-such-option"], {}, NEWEST),
    ("no_such_file", "calm", ["test_missing.py"], {}, NEWEST),
    ("version", "calm", ["--version"], {}, NEWEST),
    ("internal_error", "internal", [], {}, NEWEST),
    ("failures", "shop", [], {}, NEWEST),
    ("failures_quiet", "shop", ["-q"], {}, NEWEST),
    ("failures_quiet_twice", "shop", ["-qq"], {}, NEWEST),
    ("failures_verbose", "shop", ["-v"], {}, NEWEST),
    ("failures_verbose_twice", "shop", ["-vv"], {}, NEWEST),
    ("failures_ci", "shop", [], {"CI": "true"}, NEWEST),
    ("failures_color", "shop", ["--color=yes"], {}, NEWEST),
    ("failures_long", "shop", ["--tb=long"], {}, NEWEST),
    ("failures_short", "shop", ["--tb=short"], {}, NEWEST),
    ("failures_line", "shop", ["--tb=line"], {}, NEWEST),
    ("failures_native", "shop", ["--tb=native"], {}, NEWEST),
    ("failures_no_traceback", "shop", ["--tb=no"], {}, NEWEST),
    ("failures_quiet_twice_no_traceback", "small", ["-qq", "--tb=no"], {}, NEWEST),
    ("failures_locals", "small", ["-l"], {}, NEWEST),
    ("failures_no_summary", "small", ["--no-summary"], {}, NEWEST),
    ("failures_no_list", "small", ["-rN"], {}, NEWEST),
    ("failures_all_reasons", "small", ["-rA"], {}, NEWEST),
    ("failures_no_capture", "small", ["-s"], {}, NEWEST),
    ("failures_eight", "shop", [], {}, "8.4.2"),
    ("failures_seven", "shop", [], {}, "7.4.4"),
    ("failures_xdist", "shop", ["-n", "2"], {}, NEWEST),
    ("failures_xdist_verbose", "shop", ["-n", "2", "-v"], {}, NEWEST),
    ("failures_few", "shop", ["test_cart.py", "-k", "adds or two_apples or needs_till"], {}, NEWEST),
    # The second of two runs.
    ("failures_last_failed", "small", ["--lf"], TWICE, NEWEST),
    ("first_only", "shop", ["-x"], {}, NEWEST),
    ("first_two", "shop", ["--maxfail=2"], {}, NEWEST),
    ("many", "many", [], {}, NEWEST),
    ("subtests", "parted", [], {}, NEWEST),
    ("subtests_verbose", "parted", ["-v"], {}, NEWEST),
    ("doctests", "documented", ["--doctest-modules"], {}, NEWEST),
    ("not_collected", "torn", [], {}, NEWEST),
    ("not_collected_short", "torn", ["--tb=short", "-q"], {}, NEWEST),
    ("not_collected_but_going_on", "torn", ["--continue-on-collection-errors"], {}, NEWEST),
    ("not_collected_seven", "torn", [], {}, "7.4.4"),
    ("fake", "fake", [], {}, NEWEST),
    ("exit_in_a_test", "crash", ["-k", "before or leaves"], {}, NEWEST),
    ("exit_in_a_test_unbuffered", "crash", ["-v", "-k", "before or leaves"], {"PYTHONUNBUFFERED": "1"}, NEWEST),
    ("segfault", "crash", ["-k", "before or segfault"], {}, NEWEST),
    ("segfault_verbose", "crash", ["-v", "-k", "before or segfault"], {"PYTHONUNBUFFERED": "1"}, NEWEST),
    ("segfault_xdist", "crash", ["-n", "2", "-k", "segfault or after"], {}, NEWEST),
    ("interrupted", "stopped", ["-k", "interrupted or after or test_before"], {}, NEWEST),
    ("interrupted_after_a_failure", "stopped", ["-k", "interrupted or before"], {}, NEWEST),
    ("given_up", "stopped", ["-k", "gives or after or test_before"], {}, NEWEST),
]


def environment(more: dict[str, str]) -> dict[str, str]:
    """The environment without anything that changes what pytest writes."""
    names = (
        "PYTEST",
        "PY_COLORS",
        "PYTHON",
        "FORCE_COLOR",
        "NO_COLOR",
        "TERM",
        "CI",
        "BUILD_NUMBER",
        "COLUMNS",
        "VIRTUAL",
    )
    kept = {k: v for k, v in os.environ.items() if not k.startswith((*names, "VIRTUAL"))}
    return {**kept, "PYTHONDONTWRITEBYTECODE": "1", "UV_OFFLINE": "1", **more}


def without_paths(output: bytes, folder: Path) -> bytes:
    """Takes out what belongs to the machine: the folder of the projects, the home and the temporary folder."""
    for path, name in ((folder, "/work"), (Path.home(), "/home/dev"), (Path(tempfile.gettempdir()), "/tmp")):
        for spelling in sorted({str(path.resolve()), str(path)}, key=len, reverse=True):
            output = output.replace(spelling.encode(), name.encode())
    # The folder in which uv keeps an environment has a name that changes.
    output = re.sub(rb"/home/dev/\.cache/uv/[\w-]+/[\w-]+", b"/home/dev/env", output)
    output = re.sub(rb"pytest-of-\w+", b"pytest-of-dev", output)
    left = [word for word in (Path.home().name.encode(), b"/Users/", b"/private/", b"/var/folders/") if word in output]
    if left:
        raise SystemExit(f"something of this machine is still in the output: {left}")
    return output


def record(names: list[str]) -> None:
    """Runs pytest in copies of the projects, so that nothing is written inside the repository."""
    with tempfile.TemporaryDirectory(prefix="buddy-record-") as name:
        folder = Path(name).resolve()
        for case, project, arguments, more, version in CASES:
            if names and case not in names:
                continue
            shutil.copytree(HERE / "projects" / project, folder / project)
            command = ["uv", "run", "--quiet", "--no-project", "--python", PYTHON, "--with", f"pytest=={version}"]
            if "-n" in arguments:
                command += ["--with", f"pytest-xdist=={XDIST}"]
            if case.startswith("cov"):
                plugin, coverage = COV if version == NEWEST else OLD_COV
                command += ["--with", f"pytest-cov=={plugin}", "--with", f"coverage=={coverage}"]
            command += ["python", "-m", "pytest", *arguments]
            if version == "of the project":
                command = ["uv", "run", "--python", PYTHON, "pytest", *arguments]
            for _ in range(2 if more is TWICE else 1):
                done = subprocess.run(
                    command,
                    check=False,
                    cwd=folder / project,
                    env=environment(more),
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    timeout=120,
                )
            (HERE / f"{case}.txt").write_bytes(without_paths(done.stdout, folder))
            (HERE / f"{case}.code").write_text(f"{done.returncode}\n")
            print(f"{case}: pytest ended with {done.returncode}")
            shutil.rmtree(folder / project)


def answer(output: Path, *arguments: str) -> tuple[int, bytes, bytes]:
    """What the skill says about an output."""
    command = [str(BUDDY), "run", "test-failures", *arguments]
    done = subprocess.run(command, input=output.read_bytes(), capture_output=True, check=False, timeout=60)
    return done.returncode, done.stdout, done.stderr


def answers() -> None:
    """Writes the expected answers. Read their difference before you keep them."""
    print("\n| Fixture | pytest | Buddy | Output | Text | JSON |\n| --- | --- | --- | --- | --- | --- |")
    for case, *_ in CASES:
        output = HERE / f"{case}.txt"
        for suffix in ("out", "json", "err"):
            output.with_suffix(f".{suffix}").unlink(missing_ok=True)
        code, text, error = answer(output)
        size = output.stat().st_size
        own = output.with_suffix(".code").read_text().strip()
        if code == 2:
            output.with_suffix(".err").write_bytes(error)
            print(f"| `{case}` | {own} | 2 | {size} | — | — |")
            continue
        _, json, _ = answer(output, "--json")
        output.with_suffix(".out").write_bytes(text)
        output.with_suffix(".json").write_bytes(json)
        print(f"| `{case}` | {own} | {code} | {size} | {len(text)} | {len(json)} |")


def main() -> None:
    """Records and answers as the arguments say."""
    parser = argparse.ArgumentParser(description="Record the fixtures of `buddy run test-failures` for pytest.")
    parser.add_argument("names", nargs="*", help="only these outputs")
    parser.add_argument("--answers", action="store_true", help="only the answers")
    options = parser.parse_args()
    unknown = set(options.names) - {case for case, *_ in CASES}
    if unknown:
        parser.error(f"no such output: {', '.join(sorted(unknown))}")
    if not options.answers:
        record(options.names)
    answers()


if __name__ == "__main__":
    main()
