import warnings

import pytest


@pytest.mark.parametrize("word", ["FAILED", "ERROR", "1 failed in 0.01s", "a - b", "x] - y", "[", "é", "", "a::b", "E  "])
def test_with_word(word: str) -> None:
    assert isinstance(word, str)


def test_error_is_handled() -> None:
    warnings.warn("3 failed attempts, ERROR is only a word here", UserWarning, stacklevel=1)


@pytest.mark.skip(reason="FAILED before, 1 failed - see the error")
def test_skipped() -> None:
    raise AssertionError
