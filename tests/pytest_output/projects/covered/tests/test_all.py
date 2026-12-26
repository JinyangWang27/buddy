import pytest
from fruit.prices import price, refund


@pytest.mark.parametrize("count", [1, 11])
def test_price(count: int) -> None:
    assert price(count) < price(count, is_member=False) + 1
    assert price(count, is_member=True) < price(count)


def test_no_price() -> None:
    with pytest.raises(ValueError):
        price(-1)


def test_refund() -> None:
    assert (refund(0), refund(1)) == (0, -3)
