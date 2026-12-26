import pytest


def test_one() -> None:
    assert True


def test_two() -> None:
    assert True


@pytest.mark.skip(reason="not today")
def test_three() -> None:
    raise AssertionError
