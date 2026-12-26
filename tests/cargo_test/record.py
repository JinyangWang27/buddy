"""Records what `cargo test` writes for the crates in `crates/`, and what `buddy run test-failures` says about it.

    uv run tests/cargo_test/record.py             # all outputs, then all answers
    uv run tests/cargo_test/record.py crash late  # only these outputs, then all answers
    uv run tests/cargo_test/record.py --answers   # only the answers, with target/debug/buddy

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

# The name of the output, the crate, the arguments of `cargo test`, and more variables of the environment.
CASES: list[tuple[str, str, str, dict[str, str]]] = [
    ("pass", "calm", "", {}),
    ("quiet_pass", "calm", "-q", {}),
    ("verbose_pass", "calm", "-v", {}),
    ("nothing_ran", "calm", "nothing", {}),
    ("no_target", "calm", "--test nothing", {}),
    ("list", "calm", "-- --list", {}),
    ("no_run", "calm", "--no-run", {}),
    ("slow", "slow", "", {}),
    ("awkward", "awkward", "", {}),
    ("future_rust", "future", "", {}),
    ("failures", "shop", "--no-fail-fast", {}),
    ("color", "shop", "--no-fail-fast -- --color=always", {"CARGO_TERM_COLOR": "always", "TERM": "xterm-256color"}),
    ("fail_fast", "shop", "", {}),
    ("quiet", "shop", "-q --no-fail-fast", {}),
    ("verbose", "shop", "-v --no-fail-fast", {}),
    ("nocapture", "shop", "--lib -- --nocapture", {}),
    (
        "nocapture_backtrace",
        "shop",
        "--lib -- --nocapture --test-threads=1",
        {"RUST_BACKTRACE": "1"},
    ),
    ("show_output", "shop", "--lib -- --show-output", {}),
    ("show_output_pass", "chatty", "-- --show-output --test-threads=1", {}),
    ("backtrace", "shop", "--lib two_apples", {"RUST_BACKTRACE": "1"}),
    ("stdout_only", "shop", "--lib", {}),
    ("workspace", "pair", "--no-fail-fast", {}),
    ("doctests", "pages", "", {}),
    ("doctest_bundle", "bundle", "", {}),
    ("doctest_bundle_quiet", "bundle", "-q --no-fail-fast", {}),
    ("not_compiled", "broken", "", {}),
    ("not_compiled_color", "broken", "", {"CARGO_TERM_COLOR": "always"}),
    ("build_waits", "waiting", "--lib -p broken -p quiet", {}),
    ("build_waits_loud", "waiting", "-p broken -p loud", {}),
    ("syntax_error", "odd", "", {}),
    ("build_script", "script", "", {}),
    ("linker", "linked", "", {}),
    ("crash", "crash", "--no-fail-fast", {}),
    ("crash_one_thread", "crash", "--test a -- --test-threads=1", {}),
    ("crash_quiet", "crash", "-q --no-fail-fast", {}),
    ("noisy_crash", "noisy", "", {}),
    ("noisy_crash_quiet", "noisy", "-q -- a_is_wrong b_aborts", {}),
    ("doctest_exit", "doors", "", {}),
    ("verbose_filter", "shop", "-v --test cart -- two_apples checkout-flow", {}),
    ("stack_overflow", "deep", "-- --test-threads=1", {}),
    ("worker", "worker", "", {}),
    ("worker_one_thread", "worker", "-- --test-threads=1", {}),
    ("twins", "twins", "-- is_fine dies", {}),
    ("twins_verbose", "twins", "-v -- is_fine dies", {}),
    ("twins_exit", "twins", "-- is_fine --exact leaves tests::is_fine", {}),
    ("twins_exit_main", "twins", "-- is_fine main_leaves", {}),
    ("placed", "placed", "--no-fail-fast -- is_wrong", {}),
    ("placed_bin", "placed", "--test foo -- leaves", {}),
    ("own_harness", "silent", "", {}),
    ("own_harness_quiet", "silent", "-q", {}),
    ("own_harness_quiet_all", "silent", "-q --no-fail-fast", {}),
    ("own_harness_verbose", "silent", "-v", {}),
    ("late_exit", "late", "-- --test-threads=1", {}),
    ("fake_failures", "fake", "--no-fail-fast", {}),
    ("fake_failures_nocapture", "fake", "--no-fail-fast -- --nocapture", {}),
    ("hostile", "hostile", "-- --test-threads=1", {}),
]


def environment(more: dict[str, str]) -> dict[str, str]:
    """The environment without anything that changes what cargo writes."""
    names = ("CARGO", "RUST", "TERM", "NO_COLOR", "CLICOLOR")
    kept = {k: v for k, v in os.environ.items() if not k.startswith(names) or k in ("CARGO_HOME", "RUSTUP_HOME")}
    return {**kept, "CARGO_TERM_COLOR": "never", "RUST_BACKTRACE": "0", "CARGO_NET_OFFLINE": "true", **more}


def without_paths(output: bytes, folder: Path) -> bytes:
    """Takes out what belongs to the machine: the folder of the crates, the home and the temporary folder."""
    for path, name in ((folder, "/work"), (Path.home(), "/home/dev"), (Path(tempfile.gettempdir()), "/tmp")):
        for spelling in {str(path.resolve()), str(path)}:
            output = output.replace(spelling.encode(), name.encode())
    lines = output.splitlines(keepends=True)
    output = b"".join(line for line in lines if b"Blocking waiting for file lock" not in line)
    left = [word for word in (Path.home().name.encode(), b"/Users/", b"/private/", b"/var/folders/") if word in output]
    if left:
        raise SystemExit(f"something of this machine is still in the output: {left}")
    return output


def record(names: list[str]) -> None:
    """Runs cargo in copies of the crates, so that nothing is built inside the repository."""
    with tempfile.TemporaryDirectory(prefix="buddy-record-") as name:
        folder = Path(name).resolve()
        for case, crate, arguments, more in CASES:
            if names and case not in names:
                continue
            # A fresh copy each time, so that cargo builds and says so.
            shutil.copytree(HERE / "crates" / crate, folder / crate)
            command = ["cargo", "test", *arguments.split()]
            error = subprocess.DEVNULL if case == "stdout_only" else subprocess.STDOUT
            done = subprocess.run(
                command,
                check=False,
                cwd=folder / crate,
                env=environment(more),
                stdout=subprocess.PIPE,
                stderr=error,
                timeout=300,
            )
            output = without_paths(done.stdout, folder)
            (HERE / f"{case}.txt").write_bytes(output)
            print(f"{case}: cargo ended with {done.returncode}")
            shutil.rmtree(folder / crate)


def answer(output: Path, *arguments: str) -> tuple[int, bytes, bytes]:
    """What the skill says about an output."""
    command = [str(BUDDY), "run", "test-failures", *arguments]
    done = subprocess.run(command, input=output.read_bytes(), capture_output=True, check=False, timeout=60)
    return done.returncode, done.stdout, done.stderr


def answers() -> None:
    """Writes the expected answers. Read their difference before you keep them."""
    print("\n| Fixture | Exit code | Output | Text | JSON | Tokens |\n| --- | --- | --- | --- | --- | --- |")
    for case, *_ in CASES:
        output = HERE / f"{case}.txt"
        for suffix in ("out", "json", "err"):
            output.with_suffix(f".{suffix}").unlink(missing_ok=True)
        code, text, error = answer(output)
        size = output.stat().st_size
        if code == 2:
            output.with_suffix(".err").write_bytes(error)
            print(f"| `{case}` | 2 | {size} | — | — | — |")
            continue
        _, json, _ = answer(output, "--json")
        output.with_suffix(".out").write_bytes(text)
        output.with_suffix(".json").write_bytes(json)
        tokens = f"{round(size / 4)} → {round(len(text) / 4)}"
        print(f"| `{case}` | {code} | {size} | {len(text)} | {len(json)} | {tokens} |")


def main() -> None:
    """Records and answers as the arguments say."""
    parser = argparse.ArgumentParser(description="Record the fixtures of `buddy run test-failures`.")
    parser.add_argument("names", nargs="*", help="only these outputs")
    parser.add_argument("--answers", action="store_true", help="only the answers")
    options = parser.parse_args()
    unknown = set(options.names) - {case for case, *_ in CASES}
    if unknown:
        parser.error(f"no such output: {', '.join(sorted(unknown))}")
    version = re.sub(r"\s*\(.*", "", subprocess.check_output(["cargo", "--version"], text=True)).strip()
    print(version)
    if not options.answers:
        record(options.names)
    answers()


if __name__ == "__main__":
    main()
