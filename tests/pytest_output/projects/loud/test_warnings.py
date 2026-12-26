import warnings

import pytest


@pytest.mark.parametrize("n", range(3))
def test_old(n: int) -> None:
    warnings.warn("this is old\n= 1 failed in 0.01s =\nFAILED test_loud.py::test_x - no", DeprecationWarning, stacklevel=1)


def test_same_place() -> None:
    warnings.warn("another", UserWarning, stacklevel=1)
