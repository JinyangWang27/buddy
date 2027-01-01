"""Writes the recording that the tests replay, from what `tests/contract.rs` has compared with the real program:

python3 claude-mod/tests/record.py > claude-mod/tests/recorded.ts

With `--check` it writes nothing, and fails if the recording is not what it would write. CI runs that.
"""

import json
import sys
from pathlib import Path

RECORDING = Path(__file__).with_name("recorded.ts")
CONTRACT = Path(__file__).parents[2] / "tests/contract"


def lines(name: str) -> list[str]:
    """The lines of a file of the contract, each with its end."""
    return CONTRACT.joinpath(name).read_text(encoding="utf-8").splitlines(keepends=True)


def without_id(answers: list[str]) -> list[str]:
    """The bottles whose ID has a shape that Buddy does not make, so that the answer leaves it out."""
    return [line for line in answers if json.loads(line)["type"] == "opened" and "id" not in json.loads(line)]


def evolution(stream: list[str]) -> list[str]:
    """An evolution gets ready with its level, and the user starts it, which also changes the pet at rest. Then the
    effects are turned off."""
    types = [json.loads(line)["type"] for line in stream]
    start = next(i for i, line in enumerate(stream) if types[i] == "form" and "ready" in json.loads(line))
    end = next(i for i in range(start, len(stream)) if types[i] not in ("form", "level", "still"))
    return stream[start:end]


def recording() -> str:
    text = "// Output of `buddy frames` and `buddy open`, and SHARED, written by record.py from tests/contract/. Do not edit.\n"
    for name, output in {
        "CALM": lines("mod/calm.jsonl"),
        "WAITING": lines("mod/waiting.jsonl"),
        # Notes of the session itself, which has finished, and of one that waits.
        "NOTES": lines("mod/notes.jsonl"),
        # A Buddy with a name and a species of its own.
        "HATCHED": lines("mod/hatched.jsonl"),
        "EVOLUTION": evolution(lines("stream.jsonl")),
        # A pet of the user's own: two pictures, each shown twice.
        "OWN_PET": lines("mod/own-pet.jsonl"),
        # A pet that is not there: the notice, then the species.
        "NO_PET": lines("mod/no-pet.jsonl"),
        # A bottle, and then the session that still waits.
        "ANSWERS": lines("mod/answers.jsonl"),
        "ODD_ANSWER": without_id(lines("open.jsonl")),
        "NO_ANSWER": lines("mod/no-answer.jsonl"),
    }.items():
        strings = "".join(f"  {json.dumps(line, ensure_ascii=False)},\n" for line in output)
        text += f"\nexport const {name} = [\n{strings}]\n"
    # What the mod has as values and rules of its own, as other programs do.
    shared = CONTRACT.joinpath("shared.json").read_text(encoding="utf-8").strip()
    return f"{text}\nexport const SHARED = {shared}\n"


def main() -> None:
    if "--check" not in sys.argv[1:]:
        sys.stdout.buffer.write(recording().encode())
    elif RECORDING.read_bytes() != recording().encode():
        sys.exit(
            "claude-mod/tests/recorded.ts is not what tests/contract/ holds. Write it anew with\n"
            "    python3 claude-mod/tests/record.py > claude-mod/tests/recorded.ts\n"
            "and run the tests of the mod, which need Claude Code: claude plugin test claude-mod"
        )


if __name__ == "__main__":
    main()
