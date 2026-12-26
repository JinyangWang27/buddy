import pytest


def test_here() -> None:
    assert True


@pytest.mark.skip(reason="not now")
def test_later() -> None:
    raise AssertionError
