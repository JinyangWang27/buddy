import pytest


@pytest.mark.parametrize("n", range(300))
def test_number(n: int) -> None:
    assert n >= 0
