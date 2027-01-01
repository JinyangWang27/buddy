# 023 — A mark in the title finds the tab of Windows Terminal

**Status** Accepted. Tried in CI, not on a PC yet.

A click on the pet should go to the tab of the session. Windows Terminal sets `WT_SESSION` for each tab, but nothing takes that ID: `wt focus-tab` counts tabs in a window that has a name, and the interface for screen readers gives a tab a title and no ID. Titles repeat. Two sessions of Claude Code in one window easily have the same.

## Decision

**The console leads to the window, and a mark in its title leads to the tab.**

- A process can be asked for the window of its console, and Windows Terminal makes the window that shows a tab the owner of it. That is exact, also after a tab was moved. So the hook records only a process of the tab, and the jump looks up the rest at that moment.
- For the tab, Buddy adds 32 characters without a width to the title of that console, and looks which tab shows them. Then it takes them away. This takes a fraction of a second, or up to three seconds if the agent changes its title all the time. Nobody sees it, and no other tab can have the same.
- **If the mark shows nowhere, Buddy brings the window to the front and says that it cannot tell the tab.** It never falls back on the title, because a tab that has a name of its own leaves another one with the title that is looked for.

## An agent that goes on changing its title

An agent that works may change its title ten times a second. **From the first such change on, two marks take turns in the title, every 10 milliseconds.**

Windows Terminal does not show each title. What the names of the tabs did in CI, asked for every 50 milliseconds, fits this: it shows a change at once, waits for 200 milliseconds, shows what the title is then, and shows the next change at once again. If the agent sets a title about every 105 milliseconds, the next change is one of the agent's, without a mark, and that shows until the terminal has waited again. A mark that is only put back each time is on the tab for some 10 to 20 milliseconds before that. That is less than a look at the tabs takes, so some jumps looked for three seconds and never saw it. With two marks that take turns, the next change is nearly always one of them.

| In CI, with a title every 105 milliseconds | Jumps | Failed |
| --- | --- | --- |
| The mark put back after each look at the tabs, as before | 255 | 7 |
| One mark, put back within 5 milliseconds | 354 | 8, all on a busy machine |
| Two marks that take turns | 1794 | 0 |

The thread that does this has a high priority. On a machine with more to do than it has cores, it otherwise came every 40 milliseconds and not every 10, and one title of the agent in seven was lost, as below. With the priority, that was one in some 200, with and without load.

## What it costs

- For that moment, Buddy changes something that belongs to the agent. If it is killed in between, the title keeps characters that nobody sees until the agent sets the next one or the next jump takes them away. Two jumps to the same console at once would put back each other's marks, so the second waits for the first. A title that the agent sets in the very instant in which Buddy sets one is lost, because Windows cannot change a title only if it is still the same. That is why a quiet agent gets its mark only once. If the lost one was the last that a busy agent set, the title before it stays until the next. A screen reader may say the title once more, and that of a busy agent a few times. If no program has given the tab a title yet, it shows that of its profile, and then the title of the console, usually a path, until the next one comes.
- The CLI depends on the crate `windows`, on Windows only. The interface for screen readers is one of COM, and `windows-sys` has none of these.
- A hook joins the consoles of its parents, and has to leave its own for that. So the other commands leave it to a process of their own.

## What was not chosen

- **The tab whose title is that of the console, if there is only one.** It is wrong if the right tab was given another name, and Buddy would not notice.
- **Comparing the text on the screen** of the console with that of the tab. It is exact too, but Buddy never reads what stands in a terminal.
- **Starting sessions in windows with a name,** so that `wt` finds them. The user starts them, not Buddy.
