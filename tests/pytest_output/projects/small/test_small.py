def helper(value: int) -> None:
    assert value == 2


def test_good() -> None:
    assert True


def test_bad() -> None:
    print("a hint")
    helper(1)


def test_worse() -> None:
    raise KeyError("apple")


def test_last() -> None:
    assert True
