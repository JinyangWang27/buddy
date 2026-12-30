# 032 — Reminding of a session that waits

**Status** Accepted. Extends [decision 020](020-the-pet-on-the-desktop.md). In releases since 0.6.0. [Tried on one Mac](../tried-live.md#the-pet-on-the-desktop).

The pet waves when a session waits. Whoever is at another desk, or has something in full screen, does not see that. So after some minutes, the pet on the desktop shows one notification of the system.

The roadmap had left open who sends it, and how to send it only once, since Buddy has no service in the background and no log says whether somebody looked at a view.

## Decision

- **The pet on the desktop sends it.** It runs all day where it is used, and it is an app that the system knows by name. Hooks end at once, and `buddy watch` or the mod may be open several times. Without the pet there is no reminder.
- **Each device reminds of its own sessions only.** So a session that several devices know from a sync is told once, and nothing has to be agreed between them. The stream says of each bottle whether its session runs `here`. What this leaves out are sessions on a device without the pet, such as a server.
- **Looked after means that the bottle was opened**, in any view and on any device, or that the session went on. That is what the logs know. So whoever saw the pet wave and left it for later is reminded too.
- **Only sessions that wait, never those that have finished.** A finished one costs nothing while it lies there.
- **Once for each bottle.** A session that goes on and asks again leaves a new one. What comes due at the same moment, as after a sleep of the computer, shares one notification.
- **Five minutes, on by default**, and the menu offers 2, 5, 15 and never. After an approval, a session [counts as waiting until its tool has finished](../agent-integration.md#known-limits-of-codex). With a short time, every longer build that was just approved would be told as a session that waits. Five minutes leave out most of them. The hooks cannot tell the two apart.
- **What is already due when the app starts, or when another time is chosen, is not told.** The user is there then, and the pet waves. This also keeps a restart from telling anything twice, so nothing has to be stored.
- **A pet that is hidden or turned off is quiet.** Once it is back, it makes up for it if the session still waits.
- **It shows what the bubble shows**, the agent, the project, [the name of the session](../agent-integration.md#name-your-sessions) and the device, and nothing else. Nothing about a reminder goes into the event logs.
- **A click on it goes to the session**, with `buddy open --id`, like the menu. A pet that is hidden or off stays so. macOS can open the app for that click, or another copy of it, which looks like the user who wants the pet back. So a start within a few seconds of a click counts as part of it, and on macOS the app waits a second before it answers to a start.

## How each system shows it

| System | Way |
| --- | --- |
| macOS | `UNUserNotificationCenter`. macOS asks once whether Buddy may, at the first start with this. It works only in an app bundle, so not after `cargo run`. |
| Linux | A call to `org.freedesktop.Notifications` on the session bus. Nobody is asked, and a service such as mako or dunst has to run. |
| Windows | None yet. Windows shows no notification of an app that is not registered there, and the pet comes without an installer. The menu does not offer it. |

## What was not chosen

- **Tauri's plugin for notifications.** On macOS, its version 2.8.1 still calls `NSUserNotificationCenter`, which Apple has deprecated since macOS 11. Users of other apps report that current versions show nothing of it, and the plugin does not pass on whether it worked.
- **A process in the background, or a hook that waits.** It would work without the pet, and be the daemon that [decision 008](008-who-runs-sync.md#alternatives) did without.
- **One reminder across devices**, sent by the one the user sits at. No log says which one that is, and two that are apart could both send it.
- **Reminding again and again.** Whoever does not want to go there now has said so with the first one.

- **Taking a notification back** once the session goes on. Each system has a way, and it can be added. Until then, a click on an old one says that the session has gone on.

## Consequences

- The bottles of the stream have two more fields, `id` and `here`. With a `buddy` that does not send them, the pet reminds of nothing.
- The app has a permission on macOS for the first time. It goes by the signature of the app, so macOS may ask again for one that was built on this Mac.
