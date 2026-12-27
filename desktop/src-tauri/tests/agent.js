// Stands for an agent in a terminal, for `windows.rs`: `node agent.js FOLDER BUDDY SESSION TITLE [busy]`.
// It gives the terminal a title, which goes on changing if it is busy, and runs a hook as Claude Code does: in Git
// Bash and without a window. Then it keeps whatever the keyboard sends it in a file.
const { spawnSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const [folder, buddy, session, title, busy] = process.argv.slice(2);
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
process.stdin.setRawMode(true);
process.stdin.on("data", (keys) => fs.appendFileSync(path.join(folder, `${session}.keys`), keys));
const ready = path.join(folder, `${session}.ready`);
fs.writeFileSync(`${ready}.part`, `${process.pid} ${hook.status} ${hook.stderr}`);
fs.renameSync(`${ready}.part`, ready);
