import pytest


def test_parts(subtests: pytest.Subtests) -> None:
    for number in range(4):
        with subtests.test("part", number=number):
            assert number != 2


def test_good_parts(subtests: pytest.Subtests) -> None:
    for number in range(3):
        with subtests.test(number=number):
            assert number >= 0


def test_whole() -> None:
    assert True
