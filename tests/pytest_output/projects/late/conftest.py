def pytest_sessionfinish(session: object) -> None:
    session.exitstatus = 7


def pytest_terminal_summary(terminalreporter: object) -> None:
    terminalreporter.section("a section of a plugin")
    terminalreporter.line("Required coverage of 100% not reached")
