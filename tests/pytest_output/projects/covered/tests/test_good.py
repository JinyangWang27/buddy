from fruit.failed import retries
from fruit.prices import price


def test_price() -> None:
    assert price(2) == 6


def test_retries() -> None:
    assert retries() == 3
