def pytest_runtest_logreport(report: object) -> None:
    if getattr(report, "when", "") == "call" and "breaks" in getattr(report, "nodeid", ""):
        raise RuntimeError("the hook of the project is broken")
