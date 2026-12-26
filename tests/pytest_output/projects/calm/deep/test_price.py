import pytest


@pytest.mark.xfail(reason="the error of the price is known")
def test_round() -> None:
    assert 0.1 + 0.2 == 0.3


@pytest.mark.xfail
def test_better_than_expected() -> None:
    assert True


def test_sum() -> None:
    assert sum([1, 2]) == 3
