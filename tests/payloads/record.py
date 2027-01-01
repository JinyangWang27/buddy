"""Records what the hooks of a real agent program get, for the tests: `python3 record.py claude /path/to/claude`.

It needs tmux and git, and no account. The agent runs in a terminal of its own, or as the server behind a desktop app,
with a home folder and settings of its own, and a made-up model on this machine answers it (`model.py`). It is asked for something that needs an answer of the
user, the script gives that, and the session ends. The payloads replace those in the folder of that session, with the
paths, IDs and times changed to made-up ones. `README.md` says which versions were recorded.
"""

import json
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

import model

HERE = Path(__file__).parent
SOCKET = "buddy-payloads"
# Every event that Buddy listens to, and the neighbours of those, to see that nothing else comes.
CLAUDE = """SessionStart UserPromptSubmit PreToolUse PermissionRequest Notification PostToolUse PostToolUseFailure
    Stop SubagentStop SessionEnd""".split()
CODEX = "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse Stop Interrupt SessionEnd".split()
COPILOT = [*CLAUDE, "SubagentStart", "ErrorOccurred"]
HERMES = """on_session_start pre_llm_call pre_tool_call pre_approval_request post_approval_response post_tool_call
    post_llm_call subagent_start subagent_stop on_session_end on_session_finalize""".split()

# What Buddy reads in a hook of Hermes beside the payload, and the folder of the process that runs the hooks.
HERMES_VARIABLES = ["_HERMES_GATEWAY", "HERMES_HOME", "PWD"]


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
    return env, ["--permission-mode", "default"]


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
    return {}, ["--no-daemon"]


def copilot(root, url, command):
    settings = root / ".copilot"
    (settings / "hooks").mkdir(parents=True)
    hooks = {event: [{"type": "command", "bash": command(event), "timeoutSec": 5}] for event in COPILOT}
    (settings / "hooks" / "record.json").write_text(json.dumps({"version": 1, "hooks": hooks}))
    (settings / "config.json").write_text(json.dumps({"trustedFolders": [str(root / "web")]}))
    # Offline, it asks for no login and sends nothing to GitHub.
    return {"COPILOT_OFFLINE": "true", "COPILOT_PROVIDER_BASE_URL": f"{url}/v1", "COPILOT_MODEL": "stand-in"}, []


def qwen(root, url, command):
    settings = root / ".qwen"
    settings.mkdir()
    more = {"security": {"auth": {"selectedType": "openai"}}, "tools": {"approvalMode": "default"}}
    (settings / "settings.json").write_text(json.dumps({**grouped(CLAUDE, command), **more}))
    return {"OPENAI_API_KEY": "none", "OPENAI_BASE_URL": f"{url}/v1", "OPENAI_MODEL": "stand-in"}, []


def codebuddy(root, url, command):
    settings = root / ".codebuddy"
    settings.mkdir()
    (settings / "settings.json").write_text(json.dumps(grouped(CLAUDE, command)))
    return {"CODEBUDDY_API_KEY": "none", "CODEBUDDY_BASE_URL": f"{url}/v1", "CODEBUDDY_MODEL": "stand-in"}, []


def hermes(root, url, command, turns_to_review=0):
    settings = root / ".hermes"
    settings.mkdir()
    variables = f"env | grep -E '^({'|'.join(HERMES_VARIABLES)})=' > {root}/variables"
    # Hermes runs a command without a shell. JSON is YAML too.
    hooks = {event: [{"command": f"sh -c {shlex.quote(f'{command(event)}; {variables}')}", "timeout": 5}] for event in HERMES}
    more = {
        "model": {"provider": "custom", "default": "stand-in", "base_url": f"{url}/v1", "api_key": "none"},
        "approvals": {"mode": "manual"},
        "memory": {"nudge_interval": turns_to_review},
        "hooks_auto_accept": True,
        # What Hermes writes after a "No thanks" to its question whether to send numbers about its use.
        "telemetry": {"shared_metrics": {"enabled": False, "send": False, "offer_version": 2}},
    }
    (settings / "config.yaml").write_text(json.dumps({"hooks": hooks, **more}))
    return {}, []


def hermes_review(root, url, command):
    """After each turn, it goes over the conversation once more to learn from it. By itself, only after ten."""
    return hermes(root, url, command, 1)


BASH = {"command": "touch new", "description": "Make a file"}
ESCALATED = {"cmd": "touch new", "sandbox_permissions": "require_escalated", "justification": "To try it"}
COLOR = {"type": "object", "properties": {"color": {"type": "string", "enum": ["red", "blue"]}}}
HELPER = {
    "agent_type": "general-purpose",
    "name": "helper",
    "description": "Help",
    "mode": "sync",
    "prompt": f"CALL bash {json.dumps(BASH)}",
}
PLAN = {"summary": "Do it", "actions": ["interactive", "exit_only"], "recommendedAction": "interactive"}
QUESTION = {"question": "Which color?", "header": "Color", "options": [{"label": c, "description": c} for c in ("red", "blue")]}
QWEN_BASH = {**BASH, "is_background": False}
QWEN_HELPER = {
    "description": "Help",
    "prompt": f"CALL run_shell_command {json.dumps(QWEN_BASH)}",
    "subagent_type": "general-purpose",
    "run_in_background": False,
}
# Hermes only asks before a command that it takes for dangerous.
HERMES_BASH = {"command": "rm -rf new"}
HERMES_QUESTION = {"question": "Which color?", "choices": ["red", "blue"]}
HERMES_HELPER = {"goal": f"CALL terminal {json.dumps(HERMES_BASH)}"}
# For each session the agent, the tool that the model calls, and what the agent then shows each time it asks. The answer
# is the Enter key, if no other one stands beside that.
SESSIONS = {
    "claude": (claude, "Bash", BASH, "Do you want to"),
    "claude-name": (claude, "Bash", BASH, "Do you want to"),
    "codex": (codex, "exec_command", ESCALATED, "Would you like to"),
    "copilot": (copilot, "bash", BASH, "Do you want to"),
    "copilot-question": (copilot, "ask_user", {"message": "Which color?", "requestedSchema": COLOR}, "enter accept"),
    "copilot-plan": (copilot, "exit_plan_mode", PLAN, "Accept plan"),
    "copilot-plan-beside": (copilot, "together", {"glob": {"pattern": "*"}, "exit_plan_mode": PLAN}, "Accept plan"),
    "copilot-failure": (copilot, "view", {"path": "/nowhere"}, "Do you want to"),
    "copilot-subagent": (copilot, "task", HELPER, "Do you want to"),
    "qwen": (qwen, "run_shell_command", QWEN_BASH, "Allow execution of"),
    "qwen-question": (qwen, "ask_user_question", {"questions": [QUESTION]}, "Enter: Select"),
    "qwen-plan": (qwen, "exit_plan_mode", {"plan": "Do it"}, "Would you like to proceed"),
    "qwen-subagent": (qwen, "agent", QWEN_HELPER, "Do you want to proceed", "Approval requested by"),
    "codebuddy": (codebuddy, "Bash", BASH, "Do you want to proceed"),
    "codebuddy-question": (codebuddy, "AskUserQuestion", {"questions": [QUESTION]}, "Enter to select", "Ready to submit"),
    "qwen-desktop": (qwen, "run_shell_command", QWEN_BASH),
    "hermes": (hermes, "terminal", HERMES_BASH, "Allow once"),
    "hermes-question": (hermes, "clarify", {"questions": [HERMES_QUESTION]}, "Enter to lock"),
    "hermes-stopped": (hermes, "terminal", {"command": "sleep 20"}, ("sleep 20 · ", "C-c")),
    "hermes-subagent": (hermes, "delegate_task", HERMES_HELPER),
    "hermes-review": (hermes_review, "terminal", HERMES_BASH, "Allow once"),
}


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
        self.tmux("kill-server", check=False)
        sys.exit(f"none of {texts} appeared:\n{screen}")

    def type(self, text):
        self.tmux("send-keys", "-t", "agent", "-l", text)
        time.sleep(0.5)
        self.tmux("send-keys", "-t", "agent", "Enter")


class QwenServer:
    """What Qwen Code Desktop starts and shows in its window, and the calls that the window makes."""

    def __init__(self, folder, env, program):
        env = {**env, "QWEN_SERVER_TOKEN": "none", "QWEN_CODE_DESKTOP": "1"}
        # As in `packages/desktop/src-tauri/src/runtime.rs` of Qwen Code.
        options = ["--port", "0", "--hostname", "127.0.0.1", "--require-auth", "--workspace", folder, "--no-open"]
        command = [program, "serve", *options]
        self.process = subprocess.Popen(command, cwd=folder, env=env, stdout=subprocess.PIPE, text=True)
        self.url = next(m[0] for m in map(re.compile(r"http://127\.0\.0\.1:\d+").search, self.process.stdout) if m)

    def call(self, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        headers = {"Authorization": "Bearer none", "Content-Type": "application/json"}
        request = urllib.request.Request(self.url + path, data, headers)
        # Never through a proxy.
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=30) as answer:
            return json.load(answer)

    def wait_for(self, session, is_there):
        for _ in range(100):
            status = self.call(f"/session/{session}/status")
            if is_there(status):
                return status
            time.sleep(0.2)
        sys.exit(f"it did not come that far: {status}")

    def run(self, prompt):
        session = self.call("/session", {})["sessionId"]
        self.call(f"/session/{session}/prompt", {"prompt": [{"type": "text", "text": prompt}]})
        waiting = self.wait_for(session, lambda status: status["pendingInteractions"])["pendingInteractions"][0]
        time.sleep(1)
        once = next(option["optionId"] for option in waiting["options"] if option["kind"] == "allow_once")
        answer = {"outcome": {"outcome": "selected", "optionId": once}}
        self.call(f"/session/{session}/permission/{waiting['requestId']}", answer)
        self.wait_for(session, lambda status: not status["hasActivePrompt"])
        time.sleep(1)

    def quit(self):
        self.process.terminate()
        self.process.wait(30)


def beside_hermes(root):
    """What Buddy looks at beside the payloads: variables of the hooks, and what Hermes notes about each terminal."""
    variables = dict(line.split("=", 1) for line in (root / "variables").read_text().splitlines())
    notes = {note.name: json.loads(note.read_text()) for note in (root / ".hermes/terminal-sessions").iterdir()}
    return {"variables": variables, "terminal-sessions": notes}


def clean(text, root):
    """Takes out what belongs to this run. The same ID stays the same."""
    # Claude Code names a folder after the path, with a dash for all but letters and digits.
    text = text.replace(str(root), "/home/you").replace(re.sub("[^A-Za-z0-9]", "-", str(root)), "-home-you")
    # CodeBuddy Code has no dash in front, and keeps an underscore.
    text = text.replace(str(root)[1:].replace("/", "-"), "home-you")
    # Copilot puts instructions of its own around a prompt for a plan. They are not Buddy's to pass on.
    text = re.sub(r"\[\[PLAN\]\].*?CALL", "[[PLAN]] CALL", text)
    ids = {}
    uuid = r"[0-9a-f]{8}-[0-9a-f]{4}-([0-9a-f])[0-9a-f]{3}-[0-9a-f]{4}-[0-9a-f]{12}"
    text = re.sub(uuid, lambda m: ids.setdefault(m[0], f"00000000-0000-{m[1]}000-8000-{len(ids) + 1:012}"), text)
    midnight = lambda m: f"2026-01-01T00{m[1]}00{m[1]}00" + ".000" * bool(m[2])
    text = re.sub(r"20\d\d-\d\d-\d\dT\d\d([:-])\d\d[:-]\d\d(\.\d+)?", midnight, text)
    text = re.sub(r"/20\d\d/\d\d/\d\d/", "/2026/01/01/", text)
    text = re.sub(r'("generation_id":")[0-9a-f]{32}', r"\g<1>1", text)
    # The same goes for what Qwen Code tells its model after a command. It also puts the time into an ID.
    text = re.sub(r'\\n\\nIf this command created.*?(?=")', "", text)
    text = re.sub(r"toolu_\d{13}_\w+", "toolu_1", text)
    # Hermes has a random ID for a session, and the time in that of a subagent's. Those of a turn, a subagent, its task
    # and a message are random too.
    text = re.sub(r"local-[0-9a-f]{64}", lambda m: ids.setdefault(m[0], f"local-{len(ids) + 1:064}"), text)
    text = re.sub(r"\b[0-9a-f]{32}\b", lambda m: ids.setdefault(m[0], f"{len(ids) + 1:032}"), text)
    text = re.sub(r'("(timestamp|ts)": )\d{10}(\.\d+)?', r"\g<1>1767225600.0", text)
    text = re.sub(r'("sender_id": "uid:)\d+', r"\g<1>1000", text)
    session = lambda m: ids.setdefault(m[0], f"20260101_000000_{len(ids) + 1:06}")
    text = re.sub(r"20\d{6}_\d{6}_[0-9a-f]{6}", session, text)
    turn = lambda m: ids.setdefault(m[0], f"{m[1]}{len(ids) + 1:08}")
    text = re.sub(r"(:|sa-0-|deleg_)[0-9a-f]{8}(?![-\w])", turn, text)
    # What it writes for the model at the start of a turn of its own goes up to the end of the text.
    text = re.sub(r'(Review the conversation above|DELEGATION BATCH COMPLETE)(?:[^"\\]|\\.)*', r"\1", text)
    text = re.sub(r'("timestamp":)1\d{12}', r"\g<1>1767225600000", text)
    for left in (root.name, re.sub("[^A-Za-z0-9]", "-", root.name), str(Path.home()) + "/"):
        if left in text:
            sys.exit(f"{left} is still in a payload, so nothing was written")
    return text


def run(terminal, agent, tool, arguments, questions):
    """Takes the agent through its session."""
    if agent is codex:
        terminal.wait_for("Trust all and continue")
        terminal.tmux("send-keys", "-t", "agent", "2")
        time.sleep(0.5)
        terminal.tmux("send-keys", "-t", "agent", "Enter")
    if agent is codebuddy:
        terminal.wait_for("Trust folder only")
        terminal.tmux("send-keys", "-t", "agent", "Enter")
    terminal.wait_for("manual mode on", "Ask Codex", "Manual Approval", "Type your message", "for agents")
    terminal.type(f"CALL {tool} {json.dumps(arguments)}")
    for question in questions:
        question, key = question if isinstance(question, tuple) else (question, "Enter")
        terminal.wait_for(question)
        # Claude Code says that it waits only after about six seconds.
        time.sleep(8 if agent is claude else 2)
        terminal.tmux("send-keys", "-t", "agent", key)
    terminal.wait_for("Done.", "[exit 130]")
    if agent in (hermes, hermes_review):
        # It may start one more turn by itself, to learn from this one or once a subagent has ended.
        time.sleep(5)
    terminal.type("/exit" if agent in (claude, copilot, codebuddy) else "/quit")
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
        agent, tool, arguments, *questions = SESSIONS[name]
        env, options = agent(root, f"http://127.0.0.1:{server.server_port}", command)
        options += {
            "claude-name": ["--name", "login"],
            "copilot-plan": ["--plan"],
            "copilot-plan-beside": ["--plan"],
            "qwen-plan": ["--approval-mode", "plan"],
        }.get(name, [])
        path = f"{Path(shutil.which('node') or '/usr/bin/node').parent}:/usr/local/bin:/usr/bin:/bin"
        env = {"HOME": root, "PATH": path, "LANG": "C.UTF-8", "TERM": "xterm-256color", **env}
        if name == "qwen-desktop":
            app = QwenServer(root / "web", env, Path(program).absolute())
            try:
                app.run(f"CALL {tool} {json.dumps(arguments)}")
            finally:
                app.quit()
        else:
            terminal = Terminal(root / "web", env, [Path(program).absolute(), *options])
            try:
                run(terminal, agent, tool, arguments, questions)
            finally:
                terminal.tmux("kill-server", check=False)
                if agent in (hermes, hermes_review):
                    # Hermes runs its sessions in the background, and goes on with that for ten minutes.
                    subprocess.run([Path(program).absolute(), "gateway", "stop"], env=env, capture_output=True)

        files = sorted(raw.iterdir())
        # All at once, so that an ID is the same in all of them.
        texts = [file.read_text().strip() for file in files]
        if agent in (hermes, hermes_review):
            beside = beside_hermes(root)
            texts = [text.replace(beside["variables"]["PWD"], str(root / "gateway")) for text in texts]
            del beside["variables"]["PWD"]
            texts.append(json.dumps(beside))
        payloads = clean("\n".join(texts), root).split("\n")
        beside = payloads.pop() if agent in (hermes, hermes_review) else None
        if len(payloads) != len(files) or not files[-1].name.endswith(("-SessionEnd", "-on_session_finalize")):
            sys.exit(f"the recording is not complete: {[file.name for file in files]}")
        target = HERE / name
        shutil.rmtree(target, ignore_errors=True)
        target.mkdir()
        for number, (file, payload) in enumerate(zip(files, payloads), 1):
            event = file.name.split("-", 1)[1]
            (target / f"{number}-{event}.json").write_text(payload + "\n")
            print(f"{name}/{number}-{event}.json")
        if beside:
            (target / "beside.json").write_text(beside + "\n")


main()
