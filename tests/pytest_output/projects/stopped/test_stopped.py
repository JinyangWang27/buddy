import pytest


def test_before() -> None:
    assert True


def test_fails_before() -> None:
    raise AssertionError("before the end")


def test_interrupted() -> None:
    raise KeyboardInterrupt


def test_gives_up() -> None:
    pytest.exit("no more today", returncode=3)


def test_after() -> None:
    assert True
