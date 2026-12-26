import pytest


@pytest.mark.parametrize("n", range(250))
def test_number(n: int) -> None:
    assert n % 10 != 3, f"the number {n} is not wanted here"
