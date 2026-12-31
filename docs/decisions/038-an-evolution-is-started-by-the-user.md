# 038 — An evolution is started by the user

**Status** Accepted, not implemented. Revises [decision 035](035-forms-by-level.md): the form no longer follows from the level alone, and an evolution is an event in the logs.

By decision 035, a Buddy takes its next form as soon as its level is there, and the desktop pet plays a burst by itself. That moment comes while an agent works and the user looks elsewhere. It is over after a second and a half, and it comes a few times in a year. From now on, the level only makes an evolution ready, and the user starts it.

[Evolution](../evolution.md#ready-and-evolved) is the specification.

## Who decided

**The owner, on 2026-12-31,** after the first three slices of decision 035 were built:

- Asked whether the animation of an evolution can be watched again: that is wanted.
- "it should not be played automatically when level reached, user should manually click it to play and evolve"
- Asked whether an evolution is done once for the Buddy or once on each device: "once per buddy"
- Asked what happens to a Buddy that is already past a milestone: "start with their evolutions ready and unplayed"

Earlier on the same day, the owner had said "visual effects go to the app from now on", which [decision 035](035-forms-by-level.md#who-decided) records and which stays.

**Worked out by the assistant on the owner's behalf from these on the same day, and the owner may overrule any of it:** everything else on this page and in the specification. That includes the event and its fields, one step for each call, the name of the menu item, that a reader checks the level, the texts, the mark, what `--json` and the stream hold, that the burst plays also while a session waits, that only the device of the click has the moment, Growth without a burst, how an evolution is played again, and the order of the slices.

## Decision

- **A level makes an evolution ready, and nothing else changes by itself.** No view draws another form or plays anything because a level was reached. The [sizes](033-sizes-by-level.md) of the desktop pet still unlock by level alone.
- **`buddy evolve` does one step,** and so does the item in the menu of the desktop pet, which runs it. With several ready, each is a moment of its own. The item is named after the milestone, as in `Begin First Ascension`.
- **It writes one event, `evolved`,** with the ID of the Buddy and the key of the form, like a rename or a change of species. Once for each Buddy means that all devices have to know, and the logs are the only thing that they share.
- **The form is the highest one that has such an event and whose level is reached.** So it still follows from the logs alone, in any read order, and nothing else is stored. Two devices that evolve before they sync have the same evolution, because an event that is there twice counts once.
- **The reader checks the level, and not only the command.** For [another species](011-identity-from-the-event-logs.md#later-changes), it is the other way round. There, a reader that checks could turn a Buddy back into its first species after an update or before a sync, although its user has made that choice for good. A form is a step on the way of the level. Decision 035 already lets it fall with the level, and it comes back without a loss. In return, an event that was written by hand shows no form above the level.
- **A mark that does not move says that one is ready,** with a text at the moment of the level. It is information, so it stays with the effects off.
- **The moment plays when the user asks, also while a session waits.** Decision 035 leaves only the glow then, because nothing that comes by itself may compete with a session that waits. This does not come by itself, takes a second and a half, and covers neither the number nor the bottles.
- **Only the device of the click has the moment.** An animation that a sync brings would play without a click there.
- **It can be played again on the desktop,** as often as the user likes. That writes nothing.
- **Growth has no burst any more.** It brings no form, so there is nothing to evolve and nothing to click.

**What stays:** the milestones, the forms, their effects and colors, the art, the choice of a form for one device, which is now among those that the Buddy has evolved to, and that all of it is only a look. `evolved` earns no [XP](016-honest-xp.md) and makes no bottle, so there is nothing to farm.

## What it changes for whoever has a Buddy

**A Buddy that is past milestones starts as a hatchling, with its evolutions ready.** Its user plays them one by one, with a click for each. Until then:

- the effects are gone from `buddy watch` and the desktop pet. No release had them, so this concerns only builds of the first three slices.
- with [the new art](../evolution.md#the-art-of-the-species), a species is an infant, also one of level 60. Decision 035 had that only below level 10. The look of version 0.6.0 comes back with the first evolution.

The mark, `buddy level` and `buddy status` say what to do. The name, the species, the level, the sizes and a pet of the user's own stay as they are.

## What was not chosen

- **An evolution that comes by itself,** as the first three slices have it. The owner decided against it.
- **Once on each device,** kept in `form.json`. It would need no event, and each device could have the moment. But the owner wants it once for the Buddy, and two devices would show different forms for as long as one was not clicked.
- **To count the milestones of before as done,** without a word. Nobody with a Buddy today would then see these evolutions, and their level earned them.
- **A click on the pet as the trigger.** That click opens the most urgent bottle, which is what the pet is for. An evolution that takes its place, even once, would delay a session that waits.
- **One call for all that are ready.** The user would see only the last one.
- **A menu item named after the form,** as `Evolve to` and its title. The first would be "Evolve to Evolved".
- **An animation in the terminal.** Visual effects go to the desktop, as the owner decided.
- **To ask before it,** as `buddy species` does. That uses up something, and this does not.
- **To choose the new form for the device as well,** if another one was chosen there. The choice of a form stays until the user changes it, and `buddy evolve` says how.
- **A sign that moves, or a notification,** when one is ready. Both belong to a session that waits.

## Consequences

- Decision 035 needed nothing new from sync. Now there is one more kind of event, which older versions skip. They go on as before: one from before the forms shows none, and a build of the first three slices shows the form of the level.
- An `evolved` event of a Buddy that loses to an earlier hatch counts for nothing, as with its name. The other Buddy has its own evolutions.
- **Compacting logs one day must keep the `evolved` events** of the Buddy that counts.
- Deleting a log can take an evolution away. It is ready again then, and can be done again.
- The field `burst` of the type `level` in the stream goes, and `form` gets one. No release had it, and **none should be made between the first three slices and the one that changes them,** or users would get effects that the next version takes away again.
