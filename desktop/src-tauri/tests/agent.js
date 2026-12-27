// Stands for an agent in a terminal, for `windows.rs`: `node agent.js FOLDER BUDDY SESSION TITLE [busy | editor]`.
// It gives the terminal a title, which goes on changing if it is busy, and runs a hook as Claude Code does: in Git
// Bash and without a window. Then it keeps whatever the keyboard sends it in a file, until there is one that ends in
// `.stop`. As an editor, it runs an agent without a terminal and waits for it.
const { spawn, spawnSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const [folder, buddy, session, title, kind] = process.argv.slice(2);
if (kind === "editor") {
  const agent = spawn("node", process.argv.slice(1, -1), { windowsHide: true, stdio: "ignore" });
  agent.on("exit", () => process.exit(0));
  return;
}
const busy = kind === "busy";
let turn = 0;
const show = () => process.stdout.write(`\x1b]0;${title}${busy ? ` ${turn++}` : ""}\x07`);
show();
const payload = {
  hook_event_name: "Notification",
  notification_type: "permission_prompt",
  session_id: session,
  cwd: `C:\\work\\${session}`,
};
const hook = spawnSync("C:\\Program Files\\Git\\bin\\bash.exe", ["-c", `'${buddy}' hook claude || true`], {
  windowsHide: true,
  input: JSON.stringify(payload),
  env: { ...process.env, BUDDY_HOME: path.join(folder, "home") },
});
if (busy) {
  setInterval(show, 100);
}
if (process.stdin.isTTY) {
  process.stdin.setRawMode(true);
  process.stdin.on("data", (keys) => fs.appendFileSync(path.join(folder, `${session}.keys`), keys));
}
// Ended from outside, it would leave a tab that says so.
setInterval(() => fs.existsSync(path.join(folder, `${session}.stop`)) && process.exit(0), 50);
const ready = path.join(folder, `${session}.ready`);
fs.writeFileSync(`${ready}.part`, `${hook.status} ${hook.stderr}`);
fs.renameSync(`${ready}.part`, ready);
