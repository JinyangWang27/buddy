# 023 — A mark in the title finds the tab of Windows Terminal

**Status** Accepted. Tried in CI, not on a PC yet.

A click on the pet should go to the tab of the session. Windows Terminal sets `WT_SESSION` for each tab, but nothing takes that ID: `wt focus-tab` counts tabs in a window that has a name, and the interface for screen readers gives a tab a title and no ID. Titles repeat. Two sessions of Claude Code in one window easily have the same.

## Decision

**The console leads to the window, and a mark in its title leads to the tab.**

- A process can be asked for the window of its console, and Windows Terminal makes the window that shows a tab the owner of it. That is exact, also after a tab was moved. So the hook records only a process of the tab, and the jump looks up the rest at that moment.
- For the tab, Buddy adds 32 characters without a width to the title of that console, and looks which tab shows them. Then it takes them away. This takes a fraction of a second, or up to three seconds if the agent changes its title all the time. Nobody sees it, and no other tab can have the same.
- **If the mark shows nowhere, Buddy brings the window to the front and says that it cannot tell the tab.** It never falls back on the title, because a tab that has a name of its own leaves another one with the title that is looked for.

## What it costs

- For that moment, Buddy changes something that belongs to the agent. If it is killed in between, the title keeps characters that nobody sees until the agent sets the next one or the next jump takes them away. Two jumps to the same console at once would put back each other's marks, so the second waits for the first. A title that the agent sets in the very instant in which Buddy sets one is lost, because Windows cannot change a title only if it is still the same. A screen reader may say the title once more. If no program has given the tab a title yet, it shows that of its profile, and then the title of the console, usually a path, until the next one comes.
- The CLI depends on the crate `windows`, on Windows only. The interface for screen readers is one of COM, and `windows-sys` has none of these.
- A hook joins the consoles of its parents, and has to leave its own for that. So the other commands leave it to a process of their own.

## What was not chosen

- **The tab whose title is that of the console, if there is only one.** It is wrong if the right tab was given another name, and Buddy would not notice.
- **Comparing the text on the screen** of the console with that of the tab. It is exact too, but Buddy never reads what stands in a terminal.
- **Starting sessions in windows with a name,** so that `wt` finds them. The user starts them, not Buddy.
