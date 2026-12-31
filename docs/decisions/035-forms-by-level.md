# 035 — A Buddy takes another form with its level

**Status** Accepted. The names of the forms and the milestones and the effects in `buddy watch` and on the desktop, there with the burst, are implemented, the rest is planned. Extends [decision 006](006-your-own-pet.md), [021](021-one-look-per-device.md) and [033](033-sizes-by-level.md).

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

**The owner, on 2026-12-31:** visual effects go to the desktop pet from now on. `buddy watch` keeps the glow, the aura and the particles that it has, and gets no burst and no further effects. The mod draws none. A window with a real canvas draws them better and with less code than half blocks. The terminal view stays the one that works in every pane and over SSH.

**On the owner's behalf on 2026-12-30, and the owner may overrule it:** everything else on this page and in the specification. That includes the table of forms and effects, Growth without a form of its own, a form that follows the level down, a file of its own for the choice and the effects, the looks of version 0.6.0 as the evolved form, pictures of one size for all forms, and the order of the slices.

## Decision

- **The form is worked out from the level,** as the level is from the logs. Nothing is stored and there is no new event. So all devices with the same logs agree, and sync needs nothing new.
- **The curve and rule set 2 stay.** [The seven levels fit them](../evolution.md#the-milestones). Another curve would be a new rule set, and could lower the level of whoever has one.
- **A Buddy shows the form of its level, also if the level falls.** [Decision 033](033-sizes-by-level.md) keeps the sizes on the device instead, because the pet on the desktop needs a size before it knows the level. The form comes with the pictures, which are worked out from the logs, so there is no moment with another form that a record would have to bridge.
- **The user may choose a form for a device,** in a file of its own, `form.json`, which also holds whether the effects are on. It is no part of the identity and never leaves the device, as [decision 021](021-one-look-per-device.md) says of the look. The level is checked when the user chooses and not when the form is shown, as for [another species](011-identity-from-the-event-logs.md#later-changes).
- **The six looks of version 0.6.0 become the evolved form, unchanged.** An infant and an ascended look are drawn for each species. All have pictures of the same size.
- **An effect is worked out from the silhouette, the time and the numbers of the form only.** So it is the same for a species and for any sheet. The numbers are defined once, and each view that draws effects gets them and does so in its own medium.
- **A session that waits stays the loudest thing.** While one does, only a still glow is left.
- **It is only a look.** No command, skill or permission depends on a form, and neither does the line [`all_sizes`](../../desktop/README.md#the-size). A script that farms XP reaches level 100 in about eleven weeks, and gains a golden Buddy. The limits of rule set 2 cap what it earns, and nothing stops it, which [decision 016](016-honest-xp.md) accepts.

## What it changes for whoever has a Buddy

**Below level 10, a species becomes an infant with the update.** Until then it had the look that is now the evolved one. The name, the species, the level and everything else stay, and the look of before comes back at level 10. A pet of the user's own looks as before, and gets its first effect at level 10.

This differs from [decision 033](033-sizes-by-level.md), where an update takes nothing away. With those looks as the infants, nobody would lose anything, but they fill their pictures, so there would be no room to grow.

## What was not chosen

- **Larger pictures for the higher forms.** A species would take more room beside the bottles and above the prompt, and other sizes on the desktop.
- **The looks of version 0.6.0 as the infant form,** for the reason above.
- **An event in the logs for the chosen form.** It would follow to devices where the user wants another one, as with [the look](021-one-look-per-device.md#what-was-not-chosen).
- **To keep the choice in `look.json`.** That file has to name a look, so a form without one would be a damaged file for every Buddy from before, `buddy look --reset` deletes it, and it does not hold for a view that was asked for a pet or a species of its own.
- **To hold the new form back until the burst is over.** Views would have to go on showing the old form for a second and a half after the logs say otherwise.
- **To keep the forms that were reached on each device,** as for the sizes. It would store what the logs say already, and devices could disagree.
- **The effects as pixels in the stream.** The aura moves all the time, so each view would get new pixels without end, also for a pet that holds still. The desktop could also show them no finer than the small pictures of a species.
- **Image files for the species.** A species stands in where the files of a pet cannot be read, so it must not depend on files itself.
- **A new XP curve.** The levels fit the one there is.
- **A `--form` for a single view,** as `--species` is. It would be a documented way around the level.
