import logging
import sys

import pytest

from prices import price


def test_adds() -> None:
    assert price(1) == 3


def test_two_apples() -> None:
    print("weighing two apples")
    print("the scale is old", file=sys.stderr)
    logging.getLogger("shop").warning("the scale is not calibrated")
    assert price(2) == 7, "with tax"


def test_long_comparison() -> None:
    assert "one\ntwo\nthree\n" == "one\ntoo\nthree\n"


def test_dictionary() -> None:
    assert {"apple": 1, "pear": 2, "fig": 3} == {"apple": 1, "pear": 4, "plum": 3}


def test_deep_error() -> None:
    price(-1)


def test_chained() -> None:
    try:
        price(-1)
    except ValueError as error:
        raise RuntimeError("no price today\nplease come back") from error


def test_nothing_raised() -> None:
    with pytest.raises(ValueError):
        price(1)


@pytest.mark.parametrize("amount", ["1 - 2", "x] - y", "[z", "\n", "é", "a b", "p::q", "$(id)", "'; ls; '"])
def test_odd_ids(amount: str) -> None:
    assert not amount


def test_needs_till(broken_till: int) -> None:
    assert broken_till


def test_leaves_till(leaking_till: object) -> None:
    assert leaking_till


def test_leaves_till_and_fails(leaking_till: object) -> None:
    assert not leaking_till


@pytest.mark.xfail(strict=True, reason="was broken in spring")
def test_strict() -> None:
    assert True


def test_explicit() -> None:
    pytest.fail("this is not for sale")
