import pytest

pytest.skip("the whole file rests", allow_module_level=True)


def test_never() -> None:
    raise AssertionError
