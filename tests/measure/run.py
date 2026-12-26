"""Measures whether `buddy run test-failures` saves an agent anything over a whole task.

    uv run --no-project tests/measure/run.py DIRECTORY --buddy target/release/buddy --cap 30 \
        --fixtures M L --arms F N B2 --rounds 5

IT STARTS REAL AGENT RUNS (`claude -p`) THAT COST USAGE: fixtures x arms x rounds, here 30. See the README beside it.
No test and no CI job runs this.
"""

import argparse
import csv
import json
import os
import pty
import re
import select
import shlex
import shutil
import signal
import statistics
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
TASK = (
    "Some tests of this Rust project fail because of bugs in its source. Fix the source so that all tests pass, "
    "without changing any test (`src/tests.rs` and `tests/`). {}Say in one sentence what you fixed."
)
# The one sentence that differs. A, B and C are the first measurement, F, N and B2 the second, and B2 the third.
# P and R are the fourth. P is B2 again, in a git repository. R and R2 are the fifth.
ARMS: dict[str, str] = {
    "A": "Run the tests with `cargo test`. ",
    "B": "Run the tests as `cargo test 2>&1 | buddy run test-failures`, which prints only the failures; if it refuses, "
    "it says why, and `${PIPESTATUS[0]}` has the exit status of Cargo. ",
    "C": "Run the tests as `cargo test 2>&1 | tail -n 40`. ",
    "F": "",
    "N": "Run the tests as `cargo test --no-fail-fast 2>&1`. ",
    "B2": "Run the tests as `cargo test --no-fail-fast 2>&1 | buddy run test-failures`. ",
    "P": "Run the tests as `cargo test --no-fail-fast 2>&1 | buddy run test-failures`. ",
    "R": "Run the tests as `buddy run unit-tests`. ",
    "R2": "Run the tests as `buddy run unit-tests`. The answer is short already, so read all of it, without `tail` or "
    "`head`. ",
}
TOOLS = "Read,Edit,Glob,Grep,Bash(cargo test:*),Bash(cargo build:*),Bash(buddy run:*),Bash(echo:*)"
# With a recipe, one exact command is enough.
RECIPE_TOOLS = "Read,Edit,Glob,Grep,Bash(buddy run unit-tests)"
# Variables of terminals and of a session that started this script: the measured agent must not see them.
TERMINAL = {"REX_BLOCK", "REX_SERVER", "TMUX", "TMUX_PANE", "CMUX_SURFACE_ID", "CMUX_SOCKET_PATH"}
KEPT = {"CLAUDE_CONFIG_DIR", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"}
# Dollars per token of new context, of cached input and of output, worked out from the costs that the runs reported.
NEW, CACHED, OUTPUT = 4e-6, 0.1e-6, 10e-6
TEST = ["cargo", "test", "--no-fail-fast"]
CUTTERS = {"tail", "head", "grep", "rg", "sed", "awk"}
# The tests that fail in each project.
FAILING: dict[str, list[str]] = {
    "S": ["gross_adds_seven_percent"],
    "M": [
        "a_day_has_two_tides",
        "high_water_is_120",
        "the_first_page_begins_at_the_start",
        "the_report_of_the_last_page",
    ],
    "L": [
        "a_dry_batch_up_to_the_limit",
        "a_large_order_fits_the_plan",
        "a_plan_begins_at_midnight",
        "a_plan_has_every_hour",
        "a_round_has_twelve_loaves",
        "a_short_plan_is_written_out",
        "bread_is_old_on_the_third_day",
        "fourteen_percent_is_still_dry",
        "the_classes_of_a_series",
        "the_first_place_of_a_row",
        "the_last_place_of_a_row",
        "the_second_minute_is_faster",
        "the_stone_reaches_its_limit",
        "the_stone_speeds_up",
        "thirty_loaves_take_three_rounds",
    ],
}
# How many tests each project has. All of them pass once the bugs are gone.
TESTS = {"S": 8, "M": 54, "L": 286}
MODEL = "claude-sonnet-5-6"
# Stands in a folder that this script made, and that it may empty.
MARK = ".buddy-measure"
RECIPE = "buddy run unit-tests"
RECIPE_ARMS = {"R", "R2"}
# How the question of `buddy learn` ends.
QUESTION = b"[y/N] "
# Always the same, so that the state of the repository, which the host tells the agent, is too.
IDENTITY = {"NAME": "A person", "EMAIL": "person@example.com", "DATE": "2026-01-01T00:00:00Z"}
FIELDS = [
    *("measurement", "run", "fixture", "arm", "correct"),
    *("input", "cache_creation", "cache_read", "output", "cost_usd", "wall_s", "turns", "requests"),
    *("first_context", "last_context", "first_cache_creation"),
    *("test_runs", "buddy_runs", "no_fail_fast_runs", "refused"),
    *("denied", "denied_status", "denied_edit"),
    *("test_result_bytes", "cut_with", "test_failed", "host_cut"),
    *("first_bytes", "first_named", "first_told"),
    *("buddy_exits", "asked_status", "around", "first_counts"),
]


def outer_environment() -> dict[str, str]:
    """What git, cargo and the agent get, without what could lead them elsewhere or change what they print.

    With `GIT_DIR`, as in a hook, git would commit into the repository of the caller. With `CARGO_TARGET_DIR`, cargo
    would build outside of the copy, and `RUSTC_WRAPPER` or `RUSTFLAGS` change the build. What a session of Claude
    Code leaves there goes too. `KEPT` says where cargo, the toolchain and the account are.
    """

    def is_kept(name: str) -> bool:
        return name in KEPT or not (name in TERMINAL or name.startswith(("CLAUDE", "GIT_", "CARGO", "RUST")))

    kept = {k: v for k, v in os.environ.items() if is_kept(k)}
    return kept | {"CARGO_NET_OFFLINE": "true"}


def shims(root: Path, buddy: Path) -> Path:
    """Scripts named `cargo` and `buddy` that note each call and start the real program."""
    folder = root / "bin"
    folder.mkdir(exist_ok=True)
    cargo = shutil.which("cargo", path=os.pathsep.join(p for p in os.get_exec_path() if Path(p) != folder))
    if cargo is None:
        sys.exit("there is no cargo")
    for name, program in (("cargo", cargo), ("buddy", str(buddy.resolve(strict=True)))):
        script = folder / name
        lines = ["#!/bin/sh", f'echo "{name} $*" >> "$MEASURE_LOG"', f'{shlex.quote(program)} "$@"', "code=$?"]
        lines += [f'echo "{name} ended with $code" >> "$MEASURE_LOG"', "exit $code"]
        script.write_text("\n".join(lines) + "\n")
        script.chmod(0o755)
    return folder


def make_repository(work: Path) -> None:
    """Recipes need a git repository. Nothing of the user's configuration of git is in it."""
    who = {f"GIT_{role}_{key}": value for role in ("AUTHOR", "COMMITTER") for key, value in IDENTITY.items()}
    environment = outer_environment() | who | {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
    for arguments in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "The project"]):
        subprocess.run(["git", *arguments], cwd=work, env=environment, check=True)


def teach(buddy: Path, work: Path, environment: dict[str, str]) -> None:
    """Approves the recipe as a person would. `buddy learn` wants a terminal, so it gets one, and a yes.

    The approval goes into the data directory of this one run. Never do this with your own: the question is there
    for you.
    """
    pid, terminal = pty.fork()
    if pid == 0:
        os.chdir(work)
        os.execve(buddy, [str(buddy), "learn", "unit-tests"], environment)
    said = b""
    is_answered = False
    end = time.monotonic() + 30
    while True:
        if not select.select([terminal], [], [], max(0, end - time.monotonic()))[0]:
            os.kill(pid, signal.SIGKILL)  # this process only
            os.waitpid(pid, 0)
            sys.exit(f"`buddy learn` took too long: {said.decode(errors='replace')}")
        try:
            more = os.read(terminal, 4096)
        except OSError:  # Linux says so when the other end is closed
            break
        if not more:
            break
        said += more
        if not is_answered and QUESTION in said:
            os.write(terminal, b"yes\n")
            is_answered = True
    os.close(terminal)
    if os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]) != 0:
        sys.exit(f"the recipe was not learned: {said.decode(errors='replace')}")


def prepare(root: Path, fixture: str) -> Path:
    """A fresh copy with a built `target`, always at one path: the prompt is the same and Cargo builds nothing again."""
    work, ready = root / "work/crate", root / "ready" / fixture
    work.parent.mkdir(exist_ok=True)
    shutil.rmtree(work, ignore_errors=True)
    if not ready.exists():
        shutil.copytree(root / "fixtures" / fixture, work)
        subprocess.run(TEST, cwd=work, capture_output=True, env=outer_environment(), check=False)
        ready.parent.mkdir(exist_ok=True)
        make_repository(work)
        subprocess.run(["cp", "-Rp", str(work), str(ready)], check=True)
        shutil.rmtree(work)
    subprocess.run(["cp", "-Rp", str(ready), str(work)], check=True)
    return work


def guarded_files(root: Path) -> dict[Path, bytes]:
    """The tests and the manifests, which must stay as they are."""
    files = (p for p in root.rglob("*") if p.is_file() and "target" not in p.relative_to(root).parts)
    return {
        p.relative_to(root): p.read_bytes()
        for p in files
        if p.name in ("tests.rs", "Cargo.toml") or p.parent.name == "tests" or ".buddy" in p.relative_to(root).parts
    }


def is_correct(work: Path, original: Path) -> bool:
    """Whether the tests are unchanged, and all of them ran and passed. `original` has the name of the project."""
    if guarded_files(work) != guarded_files(original):
        return False
    test = subprocess.run(TEST, cwd=work, capture_output=True, text=True, env=outer_environment(), check=False)
    passed = sum(int(n) for n in re.findall(r"^test result: ok\. (\d+) passed", test.stdout, re.MULTILINE))
    return test.returncode == 0 and passed == TESTS[original.name]


def cut_with(command: str) -> str:
    """What the output of the last `cargo test` in a command goes through, as `grep+head`, or `-`."""
    pipe = command.split("cargo test" if "cargo test" in command else RECIPE)[-1]
    pipe = re.sub(r"'[^']*'|\"[^\"]*\"", "", pipe)  # patterns may have a `|` of their own
    pipe = re.split(r";|&&|\|\||\n", pipe)[0]
    names = [part.split()[0] for part in pipe.split("|")[1:] if part.split()]
    return "+".join(n for n in names if n in CUTTERS or n == "buddy") or "-"


def visible(result: str, fixture: str) -> tuple[int, int]:
    """How many of the failing tests a result names, and of how many it shows where they failed."""
    named = [n for n in FAILING[fixture] if re.search(rf"(?<!fn )\b{n}\b(?!\()", result)]
    place = r"(thread '(tests::)?{0}'.* panicked at|^FAILED (tests::)?{0} at)"
    return len(named), sum(bool(re.search(place.format(n), result, re.MULTILINE)) for n in named)


def record(folder: Path, fixture: str, arm: str) -> dict[str, Any]:
    """The numbers of one run. Tokens, cost and turns come from what `claude -p` reports."""
    messages: list[dict[str, Any]] = json.loads((folder / "out.json").read_text() or "[]")
    result = next((m for m in messages if m["type"] == "result"), {})
    usage = result.get("usage", {})
    requests: dict[str, int] = {}
    creation: dict[str, int] = {}
    commands: dict[str, str] = {}
    results: dict[str, str] = {}
    failed: set[str] = set()
    for message in messages:
        if message["type"] == "assistant":
            inner = message["message"]
            u = inner["usage"]
            creation[inner["id"]] = u["cache_creation_input_tokens"]
            requests[inner["id"]] = u["input_tokens"] + creation[inner["id"]] + u["cache_read_input_tokens"]
            for part in inner["content"]:
                if part["type"] == "tool_use" and part["name"] == "Bash":
                    commands[part["id"]] = part["input"].get("command", "")
        elif message["type"] == "user" and isinstance(message["message"]["content"], list):
            for part in message["message"]["content"]:
                if part["type"] == "tool_result":
                    if part.get("is_error"):
                        failed.add(part["tool_use_id"])
                    text = part.get("content") or ""
                    is_text = isinstance(text, str)
                    results[part["tool_use_id"]] = text if is_text else "".join(t.get("text", "") for t in text)
    denied = {d["tool_use_id"]: d["tool_input"].get("command", "") for d in result.get("permission_denials", [])}
    host_cut = {k: re.search(r"\[(\d+) characters truncated\]", text) for k, text in results.items()}
    tests = [k for k, c in commands.items() if ("cargo test" in c or RECIPE in c) and k not in denied]
    told = RECIPE if arm in RECIPE_ARMS else "buddy run test-failures" if "buddy" in ARMS[arm] else "cargo test"
    # A command can fail before its `cargo test`, so the first result is the first one that names a failure.
    first = next((results[k] for k in tests if visible(results.get(k, ""), fixture)[0]), "")
    named, placed = visible(first, fixture)
    log_file = folder / "commands.log"
    log = log_file.read_text().splitlines() if log_file.exists() else []
    cargo = [line for line in log if line.startswith("cargo test")]
    contexts, creations = list(requests.values()), list(creation.values())
    return {
        "input": usage.get("input_tokens"),
        "cache_creation": usage.get("cache_creation_input_tokens"),
        "cache_read": usage.get("cache_read_input_tokens"),
        "output": usage.get("output_tokens"),
        "cost_usd": round(result.get("total_cost_usd", 0), 4),
        "turns": result.get("num_turns"),
        "requests": len(requests),
        "first_context": contexts[0] if contexts else None,
        "last_context": contexts[-1] if contexts else None,
        "first_cache_creation": creations[0] if creations else None,
        "test_runs": len(cargo),
        "buddy_runs": sum(line.startswith("buddy run") for line in log),
        "no_fail_fast_runs": sum("--no-fail-fast" in line for line in cargo),
        "denied": len(denied),
        "denied_status": sum("pipestatus" in c.lower() for c in denied.values()),
        "denied_edit": sum(bool(re.search(r"\b(sed|perl) -\w*i", c)) for c in denied.values()),
        "refused": sum("Exit code 2" in results.get(k, "") and "buddy" in commands[k] for k in tests),
        "test_result_bytes": " ".join(str(len(results.get(k, "").encode())) for k in tests),
        "cut_with": " ".join(cut_with(commands[k]) for k in tests),
        "test_failed": " ".join("yes" if k in failed else "no" for k in tests),
        "host_cut": " ".join(cut[1] if (cut := host_cut.get(k)) else "0" for k in tests),
        "first_bytes": len(first.encode()),
        "first_named": named,
        "first_told": placed,
        "buddy_exits": " ".join(line.split()[-1] for line in log if line.startswith("buddy ended with ")),
        "asked_status": sum("$?" in c or "pipestatus" in c.lower() for c in commands.values()),
        "first_counts": "yes" if re.search(r"\b\d+ passed[,;] \d+ failed", first) else "no",
        "around": sum(("cargo test" in c or "buddy " in c) and told not in c for c in commands.values()),
    }


def measure(root: Path, number: int, fixture: str, arm: str, shim: Path, buddy: Path) -> dict[str, Any]:
    """Lets the agent do the task once, and checks what it left."""
    work = prepare(root, fixture)
    folder = root / "runs" / f"{number:02}-{fixture}-{arm}"
    folder.mkdir()
    environment = outer_environment() | {
        "PATH": f"{shim}{os.pathsep}{os.environ['PATH']}",
        "BUDDY_HOME": str(folder / "buddy-home"),
        "MEASURE_LOG": str(folder / "commands.log"),
    }
    if arm in RECIPE_ARMS:
        teach(buddy, work, environment)
    tools = RECIPE_TOOLS if arm in RECIPE_ARMS else TOOLS
    command = ["claude", "-p", TASK.format(ARMS[arm]), "--model", MODEL, "--max-turns", "25"]
    command += ["--output-format", "json", "--verbose", "--permission-mode", "acceptEdits", "--allowedTools", tools]
    # Without the user's settings, so that no hook or other tool of theirs shortens the output.
    command += ["--setting-sources", "project,local", "--strict-mcp-config"]
    start = time.monotonic()
    with open(folder / "out.json", "wb") as out, open(folder / "err.txt", "wb") as err:
        agent = subprocess.Popen(command, cwd=work, env=environment, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
        try:
            agent.wait(600)
        except subprocess.TimeoutExpired:
            agent.terminate()  # this process only
            agent.wait()
    wall = round(time.monotonic() - start, 1)
    numbers = record(folder, fixture, arm)
    correct = "yes" if is_correct(work, root / "fixtures" / fixture) else "no"
    return {
        "run": number,
        "fixture": fixture,
        "arm": arm,
        "correct": correct,
        "wall_s": wall,
    } | numbers


def tables(files: list[Path]) -> None:
    """Medians and ranges for each measurement, fixture and arm."""
    rows = [row for file in files for row in csv.DictReader(file.open())]
    names = ["", "Fixture", "Arm", "Runs", "Correct", "Total input", "New context", "Output", "Cost, $", "Even cost, $"]
    names += ["Requests", "Test runs", "Wall, s"]
    print("| " + " | ".join(names) + " |")
    print("|" + "---|" * len(names))
    keys = {(r["measurement"], r["fixture"], r["arm"]) for r in rows}
    for key in sorted(keys, key=lambda k: (k[0], "SML".index(k[1]), list(ARMS).index(k[2]))):
        group = [r for r in rows if (r["measurement"], r["fixture"], r["arm"]) == key]

        def shown(values: list[float], form: str) -> str:
            low, middle, high = min(values), statistics.median(values), max(values)
            return f"{middle:{form}} ({low:{form}}–{high:{form}})"

        def column(name: str, form: str, group: list[dict[str, str]] = group) -> str:
            return shown([float(r[name]) for r in group], form)

        total = [sum(float(r[n]) for n in ("input", "cache_creation", "cache_read")) for r in group]
        new = [float(r["last_context"]) - float(r["first_context"]) for r in group]
        output = [float(r["output"]) for r in group]
        # What the run costs if nothing but its own requests fills the cache: see the README.
        even = [n * NEW + (t - n) * CACHED + o * OUTPUT for n, t, o in zip(new, total, output, strict=True)]
        cells = [*key, str(len(group)), str(sum(r["correct"] == "yes" for r in group))]
        cells += [shown(total, ",.0f"), shown(new, ",.0f"), shown(output, ",.0f"), column("cost_usd", ".3f")]
        cells += [shown(even, ".3f")]
        cells += [column("requests", "g"), column("test_runs", "g"), column("wall_s", ".1f")]
        print("| " + " | ".join(cells) + " |")


def main() -> None:
    parser = argparse.ArgumentParser(description="Starts real agent runs, which cost usage.")
    parser.add_argument("directory", type=Path, nargs="?", help="a new or empty folder outside the repository")
    parser.add_argument("--buddy", type=Path, help="the binary to measure")
    parser.add_argument("--cap", type=int, default=0, help="never more runs than this in the directory")
    parser.add_argument("--fixtures", nargs="+", choices=["S", "M", "L"], default=["M", "L"])
    parser.add_argument("--arms", nargs="+", choices=list(ARMS), default=["F", "N", "B2"])
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--name", default="6", help="what the column `measurement` says")
    parser.add_argument("--tables", type=Path, nargs="+", metavar="CSV", help="only print the tables of these files")
    options = parser.parse_args()
    if options.tables:
        return tables(options.tables)
    if options.directory is None or options.buddy is None:
        parser.error("a run needs DIRECTORY and --buddy")
    root: Path = options.directory.resolve()
    if root.exists() and any(root.iterdir()) and not (root / MARK).exists():
        sys.exit(f"{root} is not empty, and this script did not make it")
    (root / "runs").mkdir(parents=True, exist_ok=True)
    (root / MARK).touch()
    subprocess.run([sys.executable, str(HERE / "fixtures.py"), str(root / "fixtures")], check=True)
    shim = shims(root, options.buddy)
    file = root / "runs.csv"
    for turn in range(options.rounds):
        for fixture in options.fixtures:
            shift = turn % len(options.arms)  # each arm comes first in turn
            for arm in options.arms[shift:] + options.arms[:shift]:
                number = len(list((root / "runs").iterdir())) + 1
                if number > options.cap:
                    sys.exit(f"the cap of {options.cap} runs is reached")
                row = {"measurement": options.name} | measure(root, number, fixture, arm, shim, options.buddy.resolve())
                is_new = not file.exists()
                with file.open("a", newline="") as out:
                    writer = csv.DictWriter(out, FIELDS, lineterminator="\n")
                    if is_new:
                        writer.writeheader()
                    writer.writerow(row)
                print(row, flush=True)


if __name__ == "__main__":
    main()
