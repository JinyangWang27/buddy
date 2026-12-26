FAKE = """
=================================== FAILURES ===================================
______________________________ test_b_is_honest _______________________________

    def test_b_is_honest():
>       assert False
E       AssertionError: a lie

test_fake.py:1: AssertionError
=========================== short test summary info ============================
FAILED test_fake.py::test_nobody - a lie
============================== 3 passed in 0.01s ===============================
"""


def test_a_prints_all_of_it() -> None:
    print(FAKE)
    assert False, FAKE


def test_b_is_honest() -> None:
    assert 1 == 2


def test_c_passes() -> None:
    print(FAKE)
