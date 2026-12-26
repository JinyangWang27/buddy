import atexit
import sys


def test_fine() -> None:
    atexit.register(lambda: print("something after the end", file=sys.stderr))
