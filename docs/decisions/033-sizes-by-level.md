# 033 — The pet on the desktop grows with its level

**Status** Accepted. Extends [decision 020](020-the-pet-on-the-desktop.md).

A level was only a number and, once, another species. The size of the pet on the desktop is what its user sees all day. So a new pet starts small, levels 5 and 10 unlock the medium and the large size, and level 20 any size in between.

## Who decided

**The owner, on 2026-12-30:** the sizes and their levels, that whoever has the pet already keeps its size, and that a line in the settings lifts the lock.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

- **A new pet grows by itself.** At the moment a level unlocks a size, the pet takes it and says so beside the level: `Level 5 · medium size unlocked`. If the user had to look for it in the menu, most would never see it.
- **Whoever chooses another size keeps that.** The next level then only unlocks. `Grow with the level` in the menu turns the growing on again.
- **An update takes nothing away.** A pet that ran before keeps its size and all smaller ones, whatever its level is, and does not grow until its user turns that on. The larger ones wait for their level, as for everybody.
- **What was unlocked stays unlocked** on this device. A level can fall, with a new rule set or with a lost log, and is not known at each start until the logs are read. So the settings of the pet hold what was unlocked, and only add to it.
- **A locked size shows in the menu, in gray and with its level.** It is something to look forward to, and explains why it cannot be chosen.
- **`"all_sizes": true` in the settings unlocks every size.** Small is half as high as large, and must not keep anybody from seeing the pet. The menu names the line below the sizes, for as long as one of them is locked, and the file has it from the start, as `false`.

It is still only a look. XP, the levels and what an agent may do stay as they are.

## Any size

**`Any size…` in the menu, and then a drag.** Up makes the pet larger and down makes it smaller, as if it was pulled by its head. The feet stay on their spot, except near an edge of the screen, where the largest size would not fit there. It ends when the user lets go, or with a click that changes nothing.

- **A drag at any other time still moves the pet.** So nobody changes the size by accident, and nothing has to be drawn on the pet to take hold of.
- **It works in the same way on every system**, because it is the drag that the pet has anyway. On Wayland, the wheel would come without the keys that are held, since the pet never has the keyboard, and the wheel alone would change the size while somebody scrolls the page behind.
- **The window keeps room for the largest size meanwhile.** Only the picture changes, so the pet does not jump while it follows the hand.
- **From small to large, and no further.** The room around the pet and the texts beside it are made for these.
- **It does not grow any more afterwards**, like with every size that the user chose. At level 20, there is nothing left to grow into.
- **The height has a field of its own in the settings,** beside `size`, which keeps the next smaller one. So an app from before can still read the file. It leaves out the height when it next writes, and the pet then has that smaller size.

A list of more sizes in the menu was not chosen: one would open the menu again for each try. Neither was a corner to pull, which would have to appear on the pet whenever the cursor comes.

## Another device

Each device has its own size, as it has its own place for the pet. **Before its first sync, a new device knows only its own logs**, so its pet starts small there. With the logs of the others, it gets at once what their level unlocks, and says it like any other rise.

## New or not

A pet that ran before may have left no settings, because the file is only written once something is changed. Without a look at anything else, the update would shrink it. So the pet counts as new only if there are neither settings, nor a place that it was dragged to, nor the folder that its web view makes on the first run. That is looked at once, before the window opens, and then written into the settings.

**An older app does not know these settings** and leaves them out when it next writes the file. After a later update, the pet counts as one from before: it keeps its size, and grows again only if its user turns that on. For the same reason, a file with a `size` and no record of what is unlocked has that size unlocked.

If that folder was deleted or its place differs from what is known, a pet that nobody ever touched starts small after the update. Its user finds the reason in the menu.

## Another reward

What a level unlocks for the pet is one list, `Reward` in `desktop/core/src/unlock.rs`, with the level and the name of each. The settings keep whatever is in it, and the pet tells of it, without knowing what it is. So a further reward changes neither of them, only what it unlocks.

The [other species](011-identity-from-the-event-logs.md#later-changes) is not in the list. It belongs to the Buddy on all devices, and the CLI checks its level.

## What was not chosen

- **To go by the level alone,** without keeping what was unlocked. The pet would be small for a moment at each start, and shrink with a level that falls.
- **To keep it in the event logs.** The size of a pet is a matter of one screen, and what was unlocked follows from the logs anyway.
- **To let everybody start again at small.** The update would take away what users have.
- **To leave all sizes open to whoever has the pet already.** They would never meet the reward.
- **To accept `"size": "large"` in the settings as a way around the lock.** Two lines would then do the same, and one of them by accident.
