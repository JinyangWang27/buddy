import pytest


def pytest_report_header() -> str:
    return "shop: made up for a recording"


@pytest.fixture
def broken_till() -> int:
    print("opening the till")
    raise RuntimeError("the till is stuck")


@pytest.fixture
def leaking_till() -> object:
    yield 1
    raise OSError("the till does not close")
