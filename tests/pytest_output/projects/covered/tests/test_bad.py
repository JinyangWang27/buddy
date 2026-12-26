from fruit.prices import price


def test_wrong_price() -> None:
    assert price(2) == 7
