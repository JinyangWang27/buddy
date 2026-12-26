import a_module_that_does_not_exist


def test_uses_it() -> None:
    assert a_module_that_does_not_exist
