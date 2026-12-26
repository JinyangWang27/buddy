"""Tests like those of a plugin for pytest: they print whole runs, and titles as pytest writes them."""

import subprocess
import sys
from pathlib import Path

INNER = "def test_inside() -> None:\n    assert 'inside' == 'wrong'\n"


def run(folder: Path, *options: str) -> None:
    (folder / "test_inner.py").write_text(INNER)
    command = [sys.executable, "-m", "pytest", "-p", "no:cacheprovider", *options]
    print(subprocess.run(command, cwd=folder, capture_output=True, text=True, check=False).stdout)


def test_a_prints_a_title() -> None:
    print("_________________ test_b_has_its_own_reason _________________")
    print("E   RuntimeError: the reason of another one")
    print("test_plugin.py:1: RuntimeError")
    raise ValueError("the first")


def test_b_has_its_own_reason() -> None:
    raise KeyError("the second")


def test_c_runs_pytest(tmp_path: Path) -> None:
    run(tmp_path)
    raise ValueError("the third")


def test_d_runs_pytest_quietly(tmp_path: Path) -> None:
    run(tmp_path, "-q")
    raise ValueError("the fourth")
