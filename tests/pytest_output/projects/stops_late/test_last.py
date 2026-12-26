import pytest


def test_one() -> None:
    assert True


def test_two() -> None:
    assert True


def test_stops() -> None:
    pytest.exit("enough for today", returncode=3)
