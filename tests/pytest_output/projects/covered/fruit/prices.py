def price(count: int, is_member: bool = False) -> int:
    if count < 0:
        raise ValueError(f"no price for {count} apples")
    if count > 10:
        total = count * 2
    else:
        total = count * 3
    if is_member:
        total -= 1
    return total


def refund(count: int) -> int:
    if count:
        return -price(count)
    return 0
