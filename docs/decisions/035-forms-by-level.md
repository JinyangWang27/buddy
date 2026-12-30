# 035 — A Buddy takes another form with its level

**Status** Accepted. Nothing of it is implemented yet. Extends [decision 006](006-your-own-pet.md), [021](021-one-look-per-device.md) and [033](033-sizes-by-level.md).

After level 20, a level unlocks nothing more, and the Buddy looks at level 60 as it did on its first day. From now on, the level gives it a form. A species is drawn in three art forms, every pet gets effects that grow with the form, and the user may show any form that was reached.

[Evolution](../evolution.md) is the specification.

## Who decided

**The owner, on 2026-12-30:**

- the seven milestones and their names,
- three art forms for the species, from infant to ascended,
- that a pet of the user's own takes part without new artwork, and may have a sheet for each form,
- effects that do not depend on the sprites,
- that the user may switch between the forms that were reached,
- that the identity, XP, skills and sync stay as they are,
- that no level gates anything that is needed for work.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page and in the specification. That includes the table of forms and effects, Growth without a form of its own, a form that follows the level down, a file of its own for the choice and the effects, today's looks as the evolved form, the same canvas for all forms, no effects in the mod at first, and the order of the slices.

## Decision

- **The form is worked out from the level,** as the level is from the logs. Nothing is stored and there is no new event. So all devices with the same logs agree, and sync needs nothing new.
- **The curve and rule set 2 stay.** [The seven levels fit them](../evolution.md#the-milestones). Another curve would be a new rule set, and could lower the level of whoever has one.
- **A Buddy shows the form of its level, also if the level falls.** [Decision 033](033-sizes-by-level.md) keeps the sizes on the device instead, because the desktop app does not know the level when it opens its window. The CLI reads the logs before it draws, so there is no moment with the wrong form that a record would have to bridge.
- **The user may choose a form for a device,** in a file of its own, `form.json`, which also holds whether the effects are on. It is no part of the identity and never leaves the device, as [decision 021](021-one-look-per-device.md) says of the look. The command checks the level and no reader does, as for [another species](011-identity-from-the-event-logs.md#later-changes).
- **Today's six looks become the evolved form, unchanged.** An infant and an ascended look are drawn for each species. All have the canvas of today, and stay letters in the source.
- **An effect knows only the silhouette, the time and a few numbers.** So it is the same for a species and for any sheet, and a new form is one more row in a table. Each view draws the effects in its own medium.
- **A session that waits stays the loudest thing.** While one does, only a still glow is left.
- **It is only a look.** No command, skill or permission depends on a form, and neither does the line [`all_sizes`](../../desktop/README.md#the-size). A script that farms XP reaches level 100 in about eleven weeks, and gains a golden Buddy. [Decision 016](016-honest-xp.md) detects such things and does not prevent them.

## What it changes for whoever has a Buddy

**Below level 10, a species becomes an infant with the update.** Until then it had the look that is now the evolved one. The name, the species, the level and everything else stay, and the look of before comes back at level 10. A pet of the user's own looks as before, and gets its first effect at level 10.

This differs from [decision 033](033-sizes-by-level.md), where an update takes nothing away. With today's looks as the infants, nobody would lose anything, but they fill the canvas, so there would be no room to grow.

## What was not chosen

- **A larger canvas for the higher forms.** The beach, the mod and the sizes on the desktop all go by 20 by 16 pixels.
- **Today's looks as the infant form,** for the reason above.
- **An event in the logs for the chosen form.** It would follow to devices where the user wants another one, as with [the look](021-one-look-per-device.md#what-was-not-chosen).
- **To keep the choice in `look.json`.** That file has to name a look, so a form without one would be a damaged file for every Buddy from before, `buddy look --reset` deletes it, and a view that was asked for a pet or a species of its own stops reading it.
- **To hold the new form back until the burst is over.** `buddy watch` and `buddy frames` would need a timer and a second state for a second and a half.
- **To keep the forms that were reached on each device,** as for the sizes. It would store what the logs say already, and devices could disagree.
- **The effects as pixels in the stream.** The aura moves all the time, so each view would get new pixels without end, also for a pet that holds still. The desktop could also draw them no finer than the CLI does.
- **Image files for the species.** They would need a loader and a place in the package, and could not be read in a review.
- **A new XP curve.** The levels fit the one there is.
- **A `--form` for a single view,** as `--species` is. It would be a documented way around the level. Tests use logs that are made up.
