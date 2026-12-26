import pytest


def test_apple() -> None:
    assert 1 + 1 == 2


@pytest.mark.parametrize("name", ["pear", "fig"])
def test_ripe(name: str) -> None:
    print("a passed test prints nothing that anybody sees")
    assert name


class TestBasket:
    def test_is_full(self) -> None:
        assert True

    @pytest.mark.skip(reason="no basket today")
    def test_is_heavy(self) -> None:
        raise AssertionError
