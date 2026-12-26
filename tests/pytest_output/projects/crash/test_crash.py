import ctypes
import os
import sys


def test_before() -> None:
    assert True


def test_fails_before() -> None:
    raise AssertionError("before the end")


def test_leaves() -> None:
    sys.stdout.flush()
    os._exit(3)


def test_segfault() -> None:
    ctypes.string_at(0)


def test_after() -> None:
    assert True
