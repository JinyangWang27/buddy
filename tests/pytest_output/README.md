# Outputs of `pytest`

`tests/pytest.rs` gives each `.txt` here to `buddy run test-failures` and compares the answer with the files beside it: `.out` for the text, `.json` for the JSON, or `.err` for what is on stderr if the skill refuses. `.code` is the exit code of pytest.

- **Recorded with pytest 9.2.0**, and some with 8.4.2 and 7.4.4, in Python 3.13 on macOS (arm64). Those with `-n` have pytest-xdist 3.9.0. Those that begin with `cov` have pytest-cov 7.1.0 with coverage 7.18.0, or in pytest 8.4.2 the older 4.1.0 with 7.6.0. All of them come from the small made-up projects in `projects/`, and most of these fail on purpose.
- `record.py` has the list of outputs, each with its project, its arguments and its version of pytest.
- pytest runs in copies of the projects in a temporary folder. In the outputs, that folder is `/work`, the home folder is `/home/dev`, the environments of uv are in `/home/dev/env` and the folder for temporary files is `/tmp`. The script stops if a user name or another such path is left.
- `inner` has tests that print whole runs of pytest, as those of a plugin do. `stops_late` and `stops_after` call `pytest.exit` at the end.
- **Do not tidy the outputs.** pytest writes spaces at the ends of some lines. `.gitattributes` keeps git from complaining about them and from changing line ends.
- Nothing in this folder is in the published package.

**Not recorded:** Windows, any plugin but xdist and pytest-cov, a version between or beyond these, and Python other than 3.13.

## After a new release of pytest

No test and no CI job runs the script. It needs the packages in the cache of uv, because it runs without network. Run it by hand, from the top of the repository. It takes less than a minute:

```sh
uv run --no-project --python 3.13 --with pytest==9.2.0 --with pytest-xdist==3.9.0 --with pytest-cov==7.1.0 python -c ''
cargo build
uv run --no-project tests/pytest_output/record.py
git diff tests/pytest_output
```

1. Put the new version into `record.py`, and fetch it as above. Keep the old one in some of the cases.
2. Read the difference. Times, addresses of objects, temporary folders and the order of tests in xdist change every time.
3. If the format changed, change `src/skills/test_failures/pytest.rs` or its parts, build, and write only the answers again with `record.py --answers`.
4. Never keep an answer that says less than pytest did, and none that is good where `.code` is not 0. A test checks the second.
5. Name the new version here, in `tests/pytest.rs` and in [the specification](../../docs/skills.md#the-output-of-pytest).

`record.py failures many` records only these two.
