"""Records what the hooks of a real agent program get, for the tests: `python3 record.py claude /path/to/claude`.

It needs tmux and git, and no account. The agent runs in a terminal of its own, with a home folder and settings of its
own, and a made-up model on this machine answers it (`model.py`). It is asked to run a command, the script approves
it, and the session ends. The payloads replace those in the folder of that agent, with the paths, IDs and times
changed to made-up ones. `README.md` says which versions were recorded.
"""

import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import model

HERE = Path(__file__).parent
SOCKET = "buddy-payloads"
# Every event that Buddy listens to, and the neighbours of those, to see that nothing else comes.
CLAUDE = """SessionStart UserPromptSubmit PreToolUse PermissionRequest Notification PostToolUse PostToolUseFailure
    Stop SubagentStop SessionEnd""".split()
CODEX = "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse Stop Interrupt SessionEnd".split()


def grouped(events, command):
    """The hooks as Claude Code and Codex have them."""
    return {"hooks": {e: [{"hooks": [{"type": "command", "command": command(e), "timeout": 3}]}] for e in events}}


def claude(root, url, command):
    settings = root / ".claude"
    settings.mkdir()
    (settings / "settings.json").write_text(json.dumps(grouped(CLAUDE, command)))
    trusted = {str(root / "web"): {"hasTrustDialogAccepted": True}}
    (root / ".claude.json").write_text(json.dumps({"hasCompletedOnboarding": True, "projects": trusted}))
    env = {
        "ANTHROPIC_BASE_URL": url,
        "ANTHROPIC_AUTH_TOKEN": "none",
        "ANTHROPIC_MODEL": "claude-sonnet-5-6",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
    }
    return env, ["--permission-mode", "default"], "Bash", {"command": "touch new", "description": "Make a file"}


def codex(root, url, command):
    settings = root / ".codex"
    settings.mkdir()
    (settings / "hooks.json").write_text(json.dumps(grouped(CODEX, command)))
    (settings / "config.toml").write_text(
        f"""model = "stand-in"
model_provider = "local"
[model_providers.local]
name = "local"
base_url = "{url}/v1"
wire_api = "responses"
[projects."{root}/web"]
trust_level = "trusted"
"""
    )
    asks = {"cmd": "touch new", "sandbox_permissions": "require_escalated", "justification": "To try it"}
    return {}, ["--no-daemon"], "exec_command", asks


AGENTS = {"claude": claude, "codex": codex}


class Terminal:
    def __init__(self, folder, env, command):
        self.tmux("kill-server", check=False)
        time.sleep(0.5)
        env = ["env", "-i", *(f"{name}={value}" for name, value in env.items())]
        self.tmux("new-session", "-d", "-s", "agent", "-x", "120", "-y", "45", "-c", folder, *env, *command)

    def tmux(self, *args, check=True):
        command = ["tmux", "-L", SOCKET, "-f", "/dev/null", *map(str, args)]
        return subprocess.run(command, check=check, capture_output=True, text=True).stdout

    def wait_for(self, *texts, seconds=30):
        """Returns the one of the texts that is on the screen."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            screen = self.tmux("capture-pane", "-p", "-t", "agent")
            for text in texts:
                if text in screen:
                    time.sleep(0.5)
                    return text
            time.sleep(0.2)
        sys.exit(f"none of {texts} appeared:\n{screen}")

    def type(self, text):
        self.tmux("send-keys", "-t", "agent", "-l", text)
        time.sleep(0.5)
        self.tmux("send-keys", "-t", "agent", "Enter")


def clean(text, root):
    """Takes out what belongs to this run. The same ID stays the same."""
    # Claude Code names a folder after the path, with a dash for all but letters and digits.
    text = text.replace(str(root), "/home/you").replace(re.sub("[^A-Za-z0-9]", "-", str(root)), "-home-you")
    ids = {}
    uuid = r"[0-9a-f]{8}-[0-9a-f]{4}-([0-9a-f])[0-9a-f]{3}-[0-9a-f]{4}-[0-9a-f]{12}"
    text = re.sub(uuid, lambda m: ids.setdefault(m[0], f"00000000-0000-{m[1]}000-8000-{len(ids) + 1:012}"), text)
    midnight = lambda m: f"2026-01-01T00{m[1]}00{m[1]}00" + ".000" * bool(m[2])
    text = re.sub(r"20\d\d-\d\d-\d\dT\d\d([:-])\d\d[:-]\d\d(\.\d+)?", midnight, text)
    text = re.sub(r"/20\d\d/\d\d/\d\d/", "/2026/01/01/", text)
    text = re.sub(r'("timestamp":)1\d{12}', r"\g<1>1767225600000", text)
    for left in (root.name, re.sub("[^A-Za-z0-9]", "-", root.name), str(Path.home()) + "/"):
        if left in text:
            sys.exit(f"{left} is still in a payload, so nothing was written")
    return text


def run(terminal, name, tool, arguments):
    """Takes the agent through its session."""
    if name == "codex":
        terminal.wait_for("Trust all and continue")
        terminal.tmux("send-keys", "-t", "agent", "2")
        time.sleep(0.5)
        terminal.tmux("send-keys", "-t", "agent", "Enter")
    terminal.wait_for("manual mode on", "Ask Codex", seconds=30)
    terminal.type(f"CALL {tool} {json.dumps(arguments)}")
    terminal.wait_for("Do you want to", "Would you like to")
    # Claude Code says that it waits only after about six seconds.
    time.sleep(8 if name == "claude" else 2)
    terminal.tmux("send-keys", "-t", "agent", "Enter")
    terminal.wait_for("Done.")
    terminal.type({"codex": "/quit"}.get(name, "/exit"))
    time.sleep(3)


def main():
    name, program = sys.argv[1:]
    server = model.start()
    # Not below /tmp, where Codex does not start. The path becomes `/home/you`.
    with tempfile.TemporaryDirectory(dir=Path.home(), ignore_cleanup_errors=True) as root:
        root = Path(root)
        raw = root / "raw"
        raw.mkdir()
        (root / "web").mkdir()
        subprocess.run(["git", "init", "-q", root / "web"], check=True)
        command = lambda event: f"cat > {raw}/$(date +%s%N)-{event}"
        env, options, tool, arguments = AGENTS[name](root, f"http://127.0.0.1:{server.server_port}", command)
        path = f"{Path(shutil.which('node') or '/usr/bin/node').parent}:/usr/local/bin:/usr/bin:/bin"
        env = {"HOME": root, "PATH": path, "LANG": "C.UTF-8", "TERM": "xterm-256color", **env}
        terminal = Terminal(root / "web", env, [Path(program).absolute(), *options])
        try:
            run(terminal, name, tool, arguments)
        finally:
            terminal.tmux("kill-server", check=False)

        files = sorted(raw.iterdir())
        # All at once, so that an ID is the same in all of them.
        payloads = clean("\n".join(file.read_text().strip() for file in files), root).split("\n")
        if len(payloads) != len(files) or not files[-1].name.endswith("-SessionEnd"):
            sys.exit(f"the recording is not complete: {[file.name for file in files]}")
        target = HERE / name
        shutil.rmtree(target, ignore_errors=True)
        target.mkdir()
        for number, (file, payload) in enumerate(zip(files, payloads), 1):
            event = file.name.split("-", 1)[1]
            (target / f"{number}-{event}.json").write_text(payload + "\n")
            print(f"{name}/{number}-{event}.json")


main()
