def check(count: int) -> None:
    if count < 0:
        raise ValueError(f"no price for {count} apples")


def price(count: int) -> int:
    check(count)
    return count * 3
