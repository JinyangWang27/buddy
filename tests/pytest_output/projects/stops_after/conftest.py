from collections.abc import Iterator

import pytest


@pytest.fixture(scope="session", autouse=True)
def shop() -> Iterator[None]:
    yield
    pytest.exit("the shop does not close", returncode=3)
