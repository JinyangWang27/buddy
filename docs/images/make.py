"""Makes the pictures of the documentation from what the real program draws.

    cargo build --release
    uv run --no-project docs/images/make.py --buddy target/release/buddy

The README beside this file says how, and what varies from one time to the next.
"""

import argparse
import base64
import fcntl
import json
import os
import pty
import re
import select
import signal
import struct
import subprocess
import tempfile
import termios
import time
import uuid
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import font
from files import Color, Pixels, write_apng, write_gif, write_png

HERE = Path(__file__).resolve().parent
DEVICE = "00000000-0000-4000-8000-0000000000d1"
# Made up, like everything else in the log. The IDs also decide where each boat lies.
SESSIONS = {
    name: str(uuid.UUID(int=(0x4000_8000 << 48) + n)) for n, name in enumerate(("harbor", "kite", "lantern"), 1)
}
DAY = 24 * 60 * 60 * 1000
# Finished turns on each of the seven days before, oldest first, and today.
PAST = [24, 61, 0, 37, 112, 18, 45]
TODAY = 34
SPECIES = ["dragon", "glint", "sprout", "ripple", "ember", "pebble"]
AFTERNOON = "15:00"
# Dots in a cell: a pixel of the beach is 5 by 5, and a letter with its gaps 5 by 10. Each dot is 2 by 2 in the file.
DOTS = 5
SCALE = 2


# ---- the made-up log


def at_three() -> str:
    """A time zone in which it is about 15:00, so that there is always a day of work behind and the same journal."""
    ahead = 15 - time.gmtime().tm_hour
    ahead -= 24 if ahead > 14 else 0
    # POSIX counts the other way round.
    return f"DEMO{-ahead:+d}"


@dataclass
class Home:
    """A data directory of its own, with nothing of the user's in it."""

    buddy: Path
    folder: Path
    species: str = "dragon"
    zone: str = field(default_factory=at_three)

    def __post_init__(self) -> None:
        (self.folder / "data/events").mkdir(parents=True)
        (self.folder / "home").mkdir()
        (self.folder / "data/device-id").write_text(DEVICE)
        self.run("device-name", "studio")

    def environment(self, time_of_day: str = AFTERNOON) -> dict[str, str]:
        """Nothing of the caller's, so that no terminal, agent or setting of theirs plays a part."""
        return {
            "PATH": "/usr/bin:/bin",
            "HOME": str(self.folder / "home"),
            "BUDDY_HOME": str(self.folder / "data"),
            "BUDDY_TIME": time_of_day,
            "TZ": self.zone,
            "TERM": "xterm-256color",
            "COLORTERM": "truecolor",
        }

    def run(self, *arguments: str, given: str = "") -> str:
        command = [str(self.buddy), *arguments]
        done = subprocess.run(command, input=given, env=self.environment(), capture_output=True, text=True, check=True)
        return done.stdout

    def write(self, events: list[dict[str, Any]]) -> None:
        with (self.folder / f"data/events/{DEVICE}.jsonl").open("a") as log:
            log.writelines(json.dumps(event) + "\n" for event in events)

    def hatch(self, ago: int = 7 * DAY) -> None:
        common = {"host": "", "session": "", "project": "", "kind": "hatched"}
        buddy = {"buddy": str(uuid.UUID(int=(0x4000_8000 << 48) + 0xB)), "name": "Long", "species": self.species}
        self.write([event("hatch", ago) | common | buddy])

    def work(self) -> None:
        """A week of turns that are over, for the shells, the castle and the level."""
        events = []
        # Yesterday is 24 hours ago. The turns of a day all lie in a few hours before 15:00.
        for days, count in enumerate([*PAST, TODAY]):
            for turn in range(count):
                ago = (len(PAST) - days) * DAY + (turn + 3) * 4 * 60_000
                of = {"host": "claude", "session": f"past-{turn % 4}", "project": "harbor"}
                name = f"{days}-{turn}"
                events.append(event(f"{name}-a", ago) | of | {"kind": "working"})
                events.append(event(f"{name}-b", ago - 90_000) | of | {"kind": "finished"})
                # Each bottle was opened, so none is left on the sand.
                events.append(event(f"{name}-c", ago - 100_000) | of | {"kind": "opened", "bottle": f"{name}-b"})
        self.write(sorted(events, key=lambda e: e["at"]))

    def hook(self, project: str, name: str, **more: str) -> None:
        """What Claude Code would tell `buddy hook` about a session."""
        given = {"session_id": SESSIONS[project], "cwd": f"/made/up/{project}", "hook_event_name": name, **more}
        self.run("hook", "claude", given=json.dumps(given))

    def starts(self, project: str) -> None:
        self.hook(project, "UserPromptSubmit")

    def finishes(self, project: str) -> None:
        self.hook(project, "Stop")

    def needs_you(self, project: str) -> None:
        self.hook(project, "Notification", notification_type="permission_prompt")


def event(name: str, ago: int) -> dict[str, Any]:
    now = int(time.time() * 1000)
    return {"v": 1, "id": name, "device": DEVICE, "device_label": "studio", "at": now - ago}


# ---- the view, in a terminal that is only a table of cells

Cell = tuple[str, Color, Color]
_SEQUENCE = re.compile(rb"\x1b\[([?0-9;:]*)([A-Za-z])|\x1b[()][A-Z0-9]|\x1b[=>78]")


class Screen:
    """Knows the few sequences that `buddy watch` writes, and fails at any other that would change the picture."""

    def __init__(self, columns: int, rows: int) -> None:
        self.columns, self.rows = columns, rows
        self.cells: list[Cell] = [(" ", (0, 0, 0), (0, 0, 0))] * (columns * rows)
        self.at = 0
        self.fore: Color = (255, 255, 255)
        self.back: Color = (0, 0, 0)
        self.rest = b""

    def feed(self, data: bytes) -> None:
        data = self.rest + data
        place = 0
        while place < len(data):
            if data[place] == 0x1B:
                found = _SEQUENCE.match(data, place)
                if not found:
                    break
                if found[2]:
                    self._obey(found[1].decode(), found[2].decode())
                place = found.end()
                continue
            length = 1 if data[place] < 0x80 else 2 if data[place] < 0xE0 else 3 if data[place] < 0xF0 else 4
            if place + length > len(data):
                break
            self.cells[self.at] = (data[place : place + length].decode(), self.fore, self.back)
            self.at = min(self.at + 1, len(self.cells) - 1)
            place += length
        self.rest = data[place:]

    def _obey(self, given: str, name: str) -> None:
        numbers = [int(n or 0) for n in given.replace(":", ";").split(";")] if not given.startswith("?") else []
        if name == "H":
            row, column = (numbers + [1, 1])[:2] if given else (1, 1)
            self.at = (max(row, 1) - 1) * self.columns + max(column, 1) - 1
        elif name == "m":
            self._paint(numbers)
        elif name == "J":
            self.cells = [(" ", self.fore, self.back)] * len(self.cells)
        elif name not in "hln":
            raise SystemExit(f"docs/images/make.py does not know the sequence {given}{name}")

    def _paint(self, numbers: list[int]) -> None:
        while numbers:
            code = numbers.pop(0)
            if code in (38, 48) and numbers[:1] == [2]:
                color = (numbers[1], numbers[2], numbers[3])
                del numbers[:4]
                if code == 38:
                    self.fore = color
                else:
                    self.back = color
            elif code in (0, 39):
                self.fore = (255, 255, 255)
            if code in (0, 49):
                self.back = (0, 0, 0)

    def picture(self) -> Pixels:
        """Two pixels for each cell, and letters from `font`."""
        picture: Pixels = []
        for y in range(self.rows):
            line = self.cells[y * self.columns : (y + 1) * self.columns]
            if all(letter == "▀" for letter, _, _ in line):
                for half in (1, 2):
                    picture += [[cell[half] for cell in line for _ in range(DOTS)]] * DOTS
                continue
            rows: Pixels = [[] for _ in range(2 * DOTS)]
            for letter, fore, back in line:
                if letter == "▀":
                    for dy, row in enumerate(rows):
                        row += [fore if dy < DOTS else back] * DOTS
                    continue
                shape = font.rows(letter) if letter != " " else []
                for dy, row in enumerate(rows):
                    dots = shape[dy - 1] if 0 < dy <= len(shape) else ""
                    row += [fore if dots[dx : dx + 1] == "#" else back for dx in range(DOTS)]
            picture += rows
        return picture


class Watch:
    """One `buddy watch` in a pseudo-terminal."""

    def __init__(self, home: Home, columns: int, rows: int, time_of_day: str) -> None:
        self.screen = Screen(columns, rows)
        self.pid, self.terminal = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
            os.execve(home.buddy, [str(home.buddy), "watch"], home.environment(time_of_day))
        self.seen = 0.0

    def press(self, key: bytes) -> None:
        os.write(self.terminal, key)

    def stop(self) -> None:
        """Ends this process and no other."""
        os.kill(self.pid, signal.SIGTERM)
        while select.select([self.terminal], [], [], 2)[0]:
            try:
                if not os.read(self.terminal, 65536):
                    break
            except OSError:
                break
        os.waitpid(self.pid, 0)
        os.close(self.terminal)


def follow(watches: list[Watch], seconds: float) -> None:
    """Reads what the views write for some time."""
    until = time.monotonic() + seconds
    while (left := until - time.monotonic()) > 0:
        for ready in select.select([w.terminal for w in watches], [], [], left)[0]:
            watch = next(w for w in watches if w.terminal == ready)
            watch.screen.feed(os.read(ready, 1 << 20))
            watch.seen = time.monotonic()


def settle(watch: Watch) -> Pixels:
    """The first whole picture. A view writes one at once, and then nothing for 100 ms or more."""
    while not watch.seen:
        follow([watch], 0.01)
    while time.monotonic() - watch.seen < 0.04:
        follow([watch], 0.01)
    return watch.screen.picture()


# ---- the pictures


def still(home: Home, columns: int, rows: int, time_of_day: str) -> Pixels:
    watch = Watch(home, columns, rows, time_of_day)
    try:
        return settle(watch)
    finally:
        watch.stop()


def portraits(home: Home, *arguments: str) -> Iterator[Pixels]:
    """The pictures of `buddy frames`, which are what the mod for Claude Code gets."""
    command = [str(home.buddy), "frames", *arguments]
    child = subprocess.Popen(command, env=home.environment(), stdout=subprocess.PIPE, text=True)
    assert child.stdout
    try:
        for line in child.stdout:
            message = json.loads(line)
            if message["type"] == "frame":
                rgba = base64.b64decode(message["pixels"])
                dots = [(rgba[i], rgba[i + 1], rgba[i + 2]) if rgba[i + 3] else None for i in range(0, len(rgba), 4)]
                width = message["width"]
                yield [dots[i : i + width] for i in range(0, len(dots), width)]
    finally:
        child.kill()
        child.wait()


def row_of(pictures: list[Pixels], gap: int) -> Pixels:
    """Pictures side by side, on nothing."""
    space: list[Color | None] = [None] * gap
    lines = []
    for parts in zip(*pictures, strict=True):
        line = list(parts[0])
        for part in parts[1:]:
            line += space + part
        lines.append(line)
    return lines


def awake(picture: Pixels) -> int:
    """How much of the eyes can be seen."""
    return sum(c == (44, 62, 58) for line in picture for c in line)


def poses(buddy: Path, folder: Path) -> list[Pixels]:
    """The dragon as it stands, with its eyes wide open, as it waves, and asleep."""
    calm, waiting, asleep = (Home(buddy, folder / name) for name in ("calm", "waiting", "asleep"))
    calm.hatch(60_000)
    waiting.hatch(60_000)
    waiting.needs_you("harbor")
    # Nothing has happened for more than ten minutes.
    asleep.hatch(60 * 60_000)
    stream = portraits(calm)
    standing = next(stream)
    wide = next(picture for picture in stream if awake(picture) > awake(standing))
    stream.close()
    return [standing, wide, next(portraits(waiting)), next(portraits(asleep))]


def day_and_night() -> list[str]:
    """From the afternoon through the night to the next one, with more steps where the light changes."""
    dusk = [f"{m // 60}:{m % 60:02}" for m in range(17 * 60 + 50, 20 * 60 + 31, 20)]
    dawn = [f"{m // 60}:{m % 60:02}" for m in range(5 * 60 + 20, 8 * 60 + 1, 20)]
    return [*dusk, "23:00", "2:00", *dawn]


# Seconds between two frames. GIF counts in hundredths.
FRAME = 0.12
# What happens, in seconds after the view has opened.
STORY = [
    (1.5, "finishes", "kite"),
    (4.8, "needs_you", "harbor"),
    (8.8, "press", "\r"),
    (11.0, "starts", "harbor"),
    (11.4, "press", "\r"),
    (13.3, "press", " "),
    (13.4, "starts", "kite"),
]
# From here on, each view with another time of day shows two frames.
LATER = 14.04


def film(home: Home) -> tuple[list[Pixels], int]:
    """All frames, and how many of them are in the afternoon.

    A view cannot change its `BUDDY_TIME`. So one is opened for each time of day, all at once and on the same log.
    Whatever moves is at the same place in all of them, and the film goes from one to the next.
    """
    times = day_and_night()
    views = [Watch(home, 80, 24, at) for at in [AFTERNOON, *times]]
    try:
        while not all(view.seen for view in views):
            follow(views, 0.01)
        start = time.monotonic()
        story = list(STORY)
        frames: list[Pixels] = []
        count = round(LATER / FRAME)
        for number in range(count + 2 * len(times)):
            until = start + number * FRAME + 0.05
            while story and start + story[0][0] <= until:
                _, what, whom = story.pop(0)
                if what == "press":
                    views[0].press(whom.encode())
                else:
                    getattr(home, what)(whom)
            view = views[0] if number < count else views[1 + (number - count) // 2]
            follow(views, max(until - time.monotonic(), 0.001))
            # Not in the middle of a picture.
            while time.monotonic() - view.seen < 0.015:
                follow(views, 0.005)
            frames.append(view.screen.picture())
        return frames, count
    finally:
        for view in views:
            view.stop()


def main() -> None:
    parser = argparse.ArgumentParser(description="Makes the pictures of the documentation.")
    parser.add_argument("--buddy", type=Path, required=True, help="the program, from a release build")
    parser.add_argument("--into", type=Path, default=HERE, help="where to write the pictures")
    parser.add_argument("--apng", action="store_true", help="also write the film as an animated PNG, demo.png")
    parser.add_argument("--only", choices=["stills", "film"], help="leave out the others")
    options = parser.parse_args()
    buddy, into = options.buddy.resolve(strict=True), options.into
    into.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="buddy-pictures-") as name:
        folder = Path(name)
        home = Home(buddy, folder / "week")
        home.hatch()
        home.work()
        if options.only != "film":
            figures = poses(buddy, folder)
            write_png(into / "dragon-poses.png", row_of(figures, 4), 8)
            write_png(into / "band-picture.png", figures[0], 16)
            bare = Home(buddy, folder / "bare")
            species = [next(portraits(bare, "--species", name)) for name in SPECIES]
            write_png(into / "species.png", row_of(species, 1), 6)
            for session in ("harbor", "kite", "lantern"):
                home.starts(session)
            home.finishes("kite")
            home.needs_you("harbor")
            for part, at in (("day", AFTERNOON), ("night", "22:30")):
                write_png(into / f"beach-{part}.png", still(home, 80, 24, at), SCALE)
            write_png(into / "strip.png", still(home, 80, 10, AFTERNOON), SCALE)
        if options.only != "stills":
            shore = Home(buddy, folder / "film")
            shore.hatch()
            shore.work()
            for session in ("harbor", "kite", "lantern"):
                shore.starts(session)
            frames, afternoon = film(shore)
            delays = [round(FRAME * 1000)] * len(frames)
            if options.apng:
                write_apng(into / "demo.png", frames, delays, SCALE)
            # One palette for the afternoon, and one for each time of day.
            rest = [frames[i : i + 2] for i in range(afternoon, len(frames), 2)]
            write_gif(into / "demo.gif", [frames[:afternoon], *rest], delays, SCALE)
    for file in sorted(into.glob("*.png")) + sorted(into.glob("*.gif")):
        print(f"{file.name}: {file.stat().st_size / 1000:.0f} kB")


if __name__ == "__main__":
    main()
