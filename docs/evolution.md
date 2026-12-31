# Evolution

A Buddy can take seven forms, one after the other. Its [level](progression.md#level) makes an evolution **ready**, and **the user starts it**, with `buddy evolve`, in the menu of the desktop pet or with `/pet-evolve` in Claude Code. A species is drawn in three art forms: infant, evolved and ascended. Every pet, also [one of your own](agent-integration.md#your-own-pet) without any new artwork, gets effects that grow with the form.

**This page describes the target, and not all of it is there.** The [slices](roadmap.md#the-slices-of-forms) 1 to 3, 4a to 4c and 5 to 8 are implemented, and no release has them yet. Of slice 5, a person still has to look at [the contact sheet](#how-they-are-checked):

| | Implemented | Planned |
| --- | --- | --- |
| The form of a Buddy | The one it has [evolved](#ready-and-evolved) to, in every view and command, or in the views [one that was chosen](#choose-a-form) for the device | — |
| Starting an evolution | [`buddy evolve`](#evolve), the item in the menu of [the desktop pet](#on-the-desktop), and `/pet-evolve` in Claude Code | — |
| At the level of a milestone | `buddy watch`, the desktop pet and the mod say what is ready and show [the mark](#how-a-user-learns-of-it) | — |
| The moment of an evolution | `buddy watch`, the desktop pet and the mod name it, and the desktop pet plays the burst, also [once more](#play-it-again) | — |

Also implemented are the names of the forms and milestones, [the art of the species](#the-art-of-the-species) in every view, [the effects](#the-effects) in `buddy watch` and on the desktop, [`buddy look --form` and `--effects`](#choose-a-form) with the submenu `Form` and the check mark `Effects`, and [sheets for the forms](#a-sheet-for-a-form) of a pet of your own. All else is planned, and each part below says so.

[Decision 035](decisions/035-forms-by-level.md) has the reasons for the forms, and [decision 038](decisions/038-an-evolution-is-started-by-the-user.md) those for evolving by hand, with who decided what. This page describes behavior and contracts and names no part of the code.

**It is only a look.** No command, skill, permission or size depends on a form. The identity, XP and sync stay as they are.

## The milestones

The curve and [rule set 2](progression.md#rule-set-2) stay. Level L starts at 50 × L × (L − 1) XP. A turn that counts earns 15 XP with its opened bottle, and an answer 20.

The table shows how many days with work it takes to reach a level, rounded up. The days are made up:

| Level | Starts at | Light: 10 turns and 2 answers a day (190 XP) | Regular: 40 turns and 10 answers (800 XP) | Heavy: 120 turns and 25 answers (2300 XP) | At the daily limit of one device (6500 XP) |
| --- | --- | --- | --- | --- | --- |
| 5 | 1000 | 6 | 2 | 1 | 1 |
| 10 | 4500 | 24 | 6 | 2 | 1 |
| 20 | 19000 | 100 | 24 | 9 | 3 |
| 30 | 43500 | 229 | 55 | 19 | 7 |
| 50 | 122500 | 645 | 154 | 54 | 19 |
| 75 | 277500 | 1461, or 4 years | 347 | 121 | 43 |
| 100 | 495000 | 2606, or about 7 years | 619 | 216 | 77 |

- **The regular day** is the one that the [acceptance test of rule set 2](roadmap.md#after-v01) uses: 3 sessions with 40 turns and 10 answers.
- **The levels fit the curve.** With regular use, two come in the first week and one within a month. Then they are one month and more apart, and the last one comes after more than a year.
- **With light use, Evolution comes within a month.** That is why the first two are early.
- **A script at the limit reaches level 100 in 11 weeks,** and sooner with several devices. That is accepted, because a form is only a look.

## The forms

| From level | Milestone | Key | Title | A species is drawn as |
| --- | --- | --- | --- | --- |
| 1 | — | `hatchling` | Hatchling | infant |
| 5 | Growth | — | — | — |
| 10 | Evolution | `evolved` | Evolved | evolved |
| 20 | Awakening | `awakened` | Awakened | evolved |
| 30 | First Ascension | `ascended` | Ascended | ascended |
| 50 | Second Ascension | `ascended-2` | Ascended II | ascended |
| 75 | Third Ascension | `ascended-3` | Ascended III | ascended |
| 100 | Legendary Ascension | `legendary` | Legendary | ascended |

**All of it is implemented.** [The art of the species](#the-art-of-the-species) says more of the last column.

- **The title names the form,** in `buddy level` and in the stream. The milestone is what [the moment of the level](#when-the-level-crosses-a-milestone) names.
- **A key never changes,** because other programs read it.
- **Growth has no form.** At level 5, the pet on the desktop grows to its medium size, as it does today.
- **The [sizes and the other species](progression.md#what-a-level-unlocks) stay at their levels.**
- **No view shows another form first.** The first picture of `buddy watch` and of `buddy frames` is of the right form, also of a chosen one, and also for a pet with [sheets for its forms](#a-sheet-for-a-form).
- **The form is the one that the user has [evolved the Buddy to](#ready-and-evolved),** as far as its level allows. A view draws that one, unless [another one was chosen](#choose-a-form) for the device.
- **The milestone also names the evolution,** where a command or a view says what is ready, and in the [menu of the desktop pet](#on-the-desktop).
- **Growth brings nothing to evolve,** and the sizes and the other species need no evolution.
- **Events, `form.json` and the `pet.json` of a pet hold the keys.** No form may be called `latest`, which has [a meaning of its own](#choose-a-form).

## Ready and evolved

**Implemented.**

- **A form is reached** once the Buddy has its level.
- **The Buddy has evolved to a form** if there is an [`evolved`](#once-for-each-buddy) event for it or for a higher form. So an event counts for its form and for every form below.
- **The form that the Buddy has** is the lower of two: the form of its level, and the highest one that it has evolved to. Without any event, it is `hatchling`.
- **An evolution is ready** if its form is reached and the Buddy has not evolved to it. Without a Buddy, there is nobody to evolve: the form is `hatchling`, and nothing is ready at any level.

**A level alone brings no new form.** Without an event that covers the form, reaching its level changes no form and starts no burst. A form that the Buddy had evolved to comes back with its level, without a text of its own and without a burst.

### Evolve

`buddy evolve` takes **one step:** the next form that is ready, in the order of the levels. `Begin <milestone>` in the [menu of the desktop pet](#on-the-desktop) and `/pet-evolve` in Claude Code run the same command. If several are ready, each needs a call or a click of its own.

```text
First Ascension: Levey is now Ascended
Ready: Second Ascension, with buddy evolve
```

The second line is there only if another one is ready. If there are several, it is [that of `buddy level`](#where-forms-show-in-commands). If this device shows another form than the Buddy has, because [one was chosen](#choose-a-form), a last line says so: ``This device shows the form Hatchling. See the new one with `buddy look --form latest` ``. `buddy evolve --json` writes one JSON object to stdout:

| Field | Meaning |
| --- | --- |
| `v` | Version of the answer, currently 1 |
| `evolved` | The step that was done: the `key` and `title` of its form, and the `milestone` that names it |
| `form` | The form that the Buddy has now, with `key` and `title`. It is that of `evolved`, unless something else, such as an older hatch, has arrived in the logs meanwhile. |
| `drawn` | Only if this device shows another form than `form`, because [one was chosen](#choose-a-form): its `key` and `title` |
| `ready` | The forms that are still ready, in the order of the levels, each with the `key` and `title` of the form and the `milestone` that names the evolution. Empty if there is none. |

- **With nothing ready, it fails** and names the lowest form that the Buddy has neither reached nor evolved to: `nothing to evolve: Evolution is ready at level 10`. With the evolutions up to level 30 done, that is `nothing to evolve: Second Ascension is ready at level 50`, also if the level has fallen since. If there is no such form, it is `nothing to evolve: Levey has had every evolution`.
- **`buddy evolve FORM` does the step only if it is the next one ready,** with the key of its form, as in `buddy evolve ascended`. Otherwise it fails and says what the form is now: `First Ascension is not the next evolution: Levey is now Ascended`. That is also what it says if nothing is ready. `hatchling` has no milestone and is named by its key. A `FORM` that is not the key of a form is refused before anything else, without repeating it: `no form has this key. Those to evolve to are evolved, awakened, ascended, ascended-2, ascended-3, legendary`. The desktop pet passes the key of the form that its menu item stands for. So a menu that is out of date, or a double click, never does another step than the one it names.
- **Two calls at once take turns,** like all commands that write an event of a Buddy. The second one sees the step of the first. It does the next step if one is ready, and otherwise fails.
- **If the log cannot be written, it fails** and nothing has changed, as with `buddy rename`.
- **Each failure** ends with exit code 1, writes no event and has one line on stderr. With `--json`, stdout stays empty.
- **It does not ask first.** Whoever calls it wants the form, and it takes nothing away.
- **It fails like [`buddy rename`](domain-model.md#the-buddy)** if there is no Buddy or part of the logs cannot be read. Afterwards it reads the logs again, and says so if the Buddy has another form than the one it evolved to, for example because an older hatch has arrived: `First Ascension is recorded, but Momo is now Hatchling`. If a log cannot be read any more by then, the command succeeds and says that the event [is recorded but may not count](domain-model.md#interrupted-writes). In `--json`, `form` and `ready` are `null` then, and `drawn` is left out. The line on stderr that names what cannot be read is there with and without `--json`.
- **`/pet-evolve` takes no key,** and answers with what `buddy evolve` says, also with the reason if it fails. Typed twice, it does two steps. With something behind it, it does nothing and says how it is used: `Type /pet-evolve alone. It does the next evolution that is ready.`
- **It earns no XP** and makes no bottle. Like any event, it ends a [nap](domain-model.md#napping).

### Once for each Buddy

An evolution is one event of the kind [`evolved`](domain-model.md#the-event-of-an-evolution) in the log of the device, with the ID of the Buddy and the key of the form. It syncs like every other event, so an evolution is done once and not on each device.

- **The order in which logs are read plays no part,** and neither does the time in the event.
- **An event that is there twice counts once.** So two devices that both evolve before they sync have one evolution, and nothing is lost.
- **An event shows no form above the level,** also one that was written by hand. It waits for the level.
- **If the level falls below a form,** for example with a new rule set or a lost log, the form falls with it. The event stays, so the form comes back with the level, without a click. The same goes for logs that [cannot be read](domain-model.md#what-cannot-be-read) when a view opens, which says `some logs unread` then.
- **An evolution belongs to one Buddy ID,** like a name. If that Buddy loses to [an earlier hatch](decisions/011-identity-from-the-event-logs.md#the-earliest-hatch), the other one has its own evolutions. The level belongs to the logs, so they are ready at once.
- **Devices that hold the same logs agree.** One that has not synced yet shows the form of its own logs.

| The logs hold | Form | Ready |
| --- | --- | --- |
| Level 9, no `evolved` | `hatchling` | — |
| Level 30, no `evolved` | `hatchling` | `evolved`, `awakened`, `ascended` |
| Level 30, `evolved` for `evolved` | `evolved` | `awakened`, `ascended` |
| Level 30, the same event in two logs | `evolved` | `awakened`, `ascended` |
| Level 30, `evolved` for `ascended` alone, for example after a lost log | `ascended` | — |
| The same at level 25 | `awakened` | — |
| The same at level 12 | `evolved` | — |
| The same at level 9 | `hatchling` | — |
| The same at level 50 | `ascended` | `ascended-2` |
| Level 30, `evolved` for another Buddy ID, or for a key that Buddy does not know | `hatchling` | `evolved`, `awakened`, `ascended` |

**A Buddy from before this** has no such event. So it starts as a hatchling, with every evolution up to its level ready, and its user plays them one by one. Right after the update, that user sees this:

- **The effects are gone** from `buddy watch` and the desktop pet until the first evolution. No release had them, so only those who built Buddy themselves lose any.
- **A species is [an infant](#the-art-of-the-species) until its first evolution,** also at level 60. That is a change for everybody with a species, whatever the level. The look of version 0.6.0 is the evolved one, so the first evolution brings it back.
- **[The mark](#how-a-user-learns-of-it) and `buddy level` say what to do.** The level, the XP, the name, the species and the sizes stay.

**An older version skips the event.** One from before the forms shows no form, as ever. One with slices 1 to 3 only, which no release is, goes on showing the form of the level.

### How a user learns of it

Quietly, and never with an animation. In `buddy watch`, on the desktop, in Claude Code and in the commands, this is implemented:

- **The moment of the level** says so for ten seconds: [`Level 30 · First Ascension ready`](#the-breakthrough).
- **A mark stays while an evolution is ready.** On the desktop, it is [a small star](#on-the-desktop), and the menu of the pet has the item. In `buddy watch`, it is a `✦` behind the level: `Lv 30 ✦`. Where there is no room for the level, there is none for the mark. In the narrowest panes, first the space between the mark and the bar goes, and then the bar.
- **The mark stands behind the texts of the moments too,** as in `Level 31! ✦` or `Evolution ✦`. It is left out where the text says `ready` itself, and where the name of an evolution fits only without it.
- **`buddy level` and `buddy status`** have [a line](#where-forms-show-in-commands).
- **In Claude Code,** the band and the pane have the same texts and the same `✦` behind the level. If the row is too short, the bar goes first, then the mark, and then the level. No bottle and no note loses its line for any of it, and the name of the Buddy gets no shorter.

The mark is there with the effects off too, in a nap and while a session waits, because it is information and no effect. One mark stands for any number of evolutions.

### On the desktop

**Implemented.**

- **The star** stands at the top left of the pet, because the [number of sessions](../desktop/README.md#what-it-does) is at the top right. [Where both stand exactly](#where-the-star-and-the-number-stand) follows from the look. It has four points and is about 13 points wide beside a small pet and about 26 beside one of medium size or larger, by whole pixels at every scale of the display. It is in the main color of the form with an edge in its pale tint, and around that a line in a dark shade of the main color. The tint shows on a dark background and the shade on a light one, also for `glint`, whose main color is nearly white. It does not move or blink, also while the pet jumps, and clicks go through it. It covers neither the number nor a text. While the pet is gray, the star is too.
- **`Begin <milestone>`** is the first item of the menu, such as `Begin Evolution` or `Begin First Ascension`, and is there only while an evolution is ready. It names the next one, by the `milestone` in [`ready`](#in-the-stream), so the app needs no list of names, and passes the `key` from there to `buddy evolve`. While the menu is open at the pointer, the item keeps its name and its key, and does not go. If the command fails, the pet says why, as in `buddy evolve did not work: Evolution is not the next evolution: Levey is now Evolved`.
- **A click while a burst still plays** does the next step. The new burst takes the place of the old one.
- **While the pet is hidden, the item is gray,** because nobody would see the moment. That holds for `Hide` and for `buddy desktop off`. It is also gray while the pet is, because no stream would tell of the evolution then. `buddy evolve` works all the same.
- **A click on the pet stays what it is.** It opens the most urgent bottle.
- **With an older `buddy`,** there is no star and no item.

#### Where the star and the number stand

Beside a usual evolved look, which fills the first 16 of the 20 columns of its picture from the top row on, they stand at the upper corners of the picture. **Beside a smaller species, they move in** by as much as it is smaller at rest: the star down and to the right, the number down and to the left. So they are as close to an infant as to any other look.

| Look | How far they move in, in pixels of the species |
| --- | --- |
| Infants | 3 to 8 down. The star 2 or 3 to the right, and beside `dragon`, whose tail is there, not at all. The number 2 or 3 to the left. |
| Evolved | At most 1: beside `ember` each to its side, and beside `glint` and `pebble` down |
| Ascended | 0 |

- **They never move out,** so the window stays as large as it was, and they are clear of the texts above and below the pet.
- **They follow the look at rest,** and not what the pet does. A wave, a nap or a jump does not move them.
- **They move once for a new look,** as soon as the stream has said how it looks at rest. That is right after its first picture and its `form`, in the same moment. Until then, they stay where they were. They also stay while the stream starts anew.
- **Beside a pet of your own, they stay at the corners of its picture,** also if it has [a sheet for its form](#a-sheet-for-a-form). It can have any shape, and other poses may fill what is empty at rest, so there is no usual look to measure it by.
- **With an older `buddy`** that does not say how the pet looks at rest, they stay there too.

### Play it again

**Implemented.** `Play again` in the menu of the desktop pet is a submenu with the evolutions up to the form that the Buddy has, by their milestones and the highest first. It is a list and not one item for the last one, because somebody who played several in a row may want to see any of them. One that is only ready is not in it, and one whose level is gone comes back with the level.

| When | What shows |
| --- | --- |
| For one second | The look before, with the effects of its form |
| Then for ten seconds | The look after, with the name of the evolution. [The burst](#the-effects) plays at its start. |
| After that | The pet as it would have been without, with its star, its number and its texts |

- **It writes nothing and changes nothing,** on this device or another. No other view shows anything of it.
- **It shows the looks that the pet has now** in these two forms, so a species or a pet of your own, with or without [sheets for its forms](#a-sheet-for-a-form). [A chosen form](#choose-a-form) plays no part, and is back afterwards.
- **The pet holds still in both looks,** as it is at rest. It does not wave or nap in these eleven seconds, but it still jumps and leans. The number of sessions, the bubble and a click on the pet are as always. Until it is over, a click goes by the outline that the pet would have without it.
- **The star and the number** [stand beside the look that shows](#where-the-star-and-the-number-stand), and the star has its color. The icon in the menu bar stays as it is.
- **The rules of [the moment](#when-the-user-evolves-the-buddy) hold:** it plays also while a session waits, without the burst if the effects are off, and with a still flash with reduced motion.
- **A second click** starts anew, in the place of the first. What was told before it, such as a new level, ends with the click. A level that comes later takes the place of the name.
- **Anything that changes how the pet looks ends it,** and shows at once: an evolution of the user's own with its burst, another pet, another form, or the effects turned off or on. So does a pet that is hidden or turns gray. It does not go on later. Around a chosen `hatchling`, the stream looks the same with the effects on and off, so there the switch does not end it.
- **A drag does not end it.** The looks change meanwhile, and the name shows from the drop on, if its time is not over.
- **While nobody would see it, the submenu is gray:** while the pet is hidden or gray, and after `buddy desktop off`. It is also gray without any evolution, and with an older `buddy`.
- **If it cannot be played,** for example because the menu was out of date, the pet says why.

**The looks and colors come from `buddy`,** and the app keeps no table of them. `buddy frames --again KEY`, with the key of the form after the evolution, writes [a few messages of the stream](integration-reference.md#an-evolution-that-is-played-again) and ends. It checks again that the Buddy has got that far, so it is no way around the level.

## Choose a form

**Implemented.** What is drawn of a form is its effects, its title and, for a species, [its look](#the-art-of-the-species), or for a pet of your own [the sheet](#a-sheet-for-a-form) that it has for the form.

| Command | Effect |
| --- | --- |
| `buddy look --form KEY` | Shows this form on this device, if the Buddy has evolved to it and its level is there |
| `buddy look --form latest` | Shows the form that the Buddy has, as without any choice |
| `buddy look --effects off` | No effects on this device. The forms still change. |
| `buddy look --effects on` | Effects again, as without any choice |

- **It is checked when you choose,** and not when the form is shown, as for [another species](domain-model.md#another-species). A form that is not reached is refused with the level that it needs, and one that is ready with `buddy evolve`. So is a key that no form has, with the list of the keys. Each has exit code 1 and one line on stderr, and nothing changes then:

```text
buddy look: Ascended II needs level 50. The form on this device stays as it was
```

- **Without a Buddy,** only `hatchling` can be chosen.
- **If part of the logs cannot be read,** what is known decides. A refusal then names what is missing.
- **A chosen form stays if the level falls later.** It is also shown if the Buddy has not evolved to it, for example because a log is gone or somebody wrote the file by hand. `buddy level` goes on naming the form that the Buddy has.
- **A chosen form stays when the Buddy evolves,** also if it was the newest one until then. A species keeps the look of the chosen form, and the moment plays around it, also around `hatchling`, which has no effects of its own. `buddy evolve` [adds](#evolve) that this device shows another form.
- **Both are kept in `form.json`** in the [data directory](architecture.md#data-directory), a file of a few bytes that never leaves the device. It is one JSON object, such as `{"form":"evolved","effects":false}`. A field that is missing means no choice, so `--effects on` takes `effects` out and `--form latest` takes `form` out. A field that Buddy does not know, for example from a later version, stays in its place with its value as it is written. If the file would get longer than 1024 bytes, the command fails and changes nothing. The file is removed once no field is left.
- **They hold for whatever is drawn.** The [look](agent-integration.md#one-look-for-every-view) has its own file, `look.json`. So a new look and `buddy look --reset` change neither the form nor the effects, and the form and the effects never change which pet is drawn.
- **Each is a command of its own.** `--form` and `--effects` go with no other option of `buddy look`, and not with each other. Without an option, `buddy look` also says which form was chosen, if one was, and that the effects are off, if they are.
- **A `form.json` that makes no sense counts as not there,** and `buddy status` says so. The same goes for a `form` that is no text, for a link, for anything else that is no file, and for one of more than 1024 bytes. Then no form is chosen, and the effects are on, also in an open view. Either command makes it count again, unless it is a folder: a field that makes no sense goes, and the others stay. If the system cannot read the file, or the data directory is away, both commands fail and change nothing, and an open view keeps what it has.
- **A `form` that this version does not know,** for example from a later one, counts as no choice of a form. The effects keep their value, and `buddy status` says that the chosen form is not known to this version. `--effects` leaves the field as it is, and `--form` replaces it or takes it out.
- **Of two commands at once, both choices are kept.** One waits for the other, for a second at most, and then fails and changes nothing. Views never wait.
- **Every open view follows.** It does so within about half a second, also if it was asked for a pet or a species of its own.
- **A Buddy from before this feature** ignores the file, and shows what it always did.
- **`buddy watch` and `buddy frames` have no option for a form.** It would be a way around the level. `buddy frames --again` [plays only what the Buddy has had](#play-it-again).

`buddy status --json` has a field `forms` for the menu of the desktop pet:

| Field | Meaning |
| --- | --- |
| `all` | Every form in the order of the levels, each with `key`, `title`, `level`, `reached`, which is `true` if the level is there, and `evolved`, which is `true` if the Buddy has [evolved to it](#ready-and-evolved), also while its level is not there, and always for `hatchling`. `milestone` is the name of its evolution, for [`Play again`](#play-it-again), or `null` for `hatchling`. |
| `ready` | The forms that are ready, in the order of the levels, each with the `key` and `title` of the form and the `milestone` that names the evolution. The first is the next one. Empty if there is none. |
| `chosen` | The key of the chosen form, or `null` without a choice, and for one that this version does not know |
| `is_chosen_unknown` | `true` if `form.json` names a form that this version does not know, else `false` |
| `drawn` | The key of the form that views draw: the chosen one, else the one that the Buddy has |
| `effects` | `false` after `buddy look --effects off`, else `true` |
| `why_not` | One line that says why `form.json` does not count, or `null` if it does or is not there |

The menu of the desktop pet runs `buddy look` too, so every view on the device changes with a choice. It has the check mark `Effects`, and a submenu `Form` with `Latest` and all forms:

- **A mark** stands at the chosen form, or at `Latest` without a choice.
- **What cannot be chosen is gray.** A form that is not reached has its level beside it, like the [sizes](../desktop/README.md#the-size), as in `Ascended (from level 30)`, and one that is ready says so: `Awakened (ready)`. A chosen form whose level is gone is gray too, and keeps its mark.
- **If the command fails,** for example because the menu was out of date, the pet says why.
- **With a `buddy` that has no `chosen` yet,** the submenu is gray.

## The art of the species

**Implemented.** Each species has a look for each of the three art forms, awake, waving and napping, in `buddy watch`, inside Claude Code and on the desktop. They come with Buddy, are its own designs, and hold nothing with a licence of its own.

**The look follows the form that is drawn:** [the chosen one](#choose-a-form) on this device, else [the one that the Buddy has](#ready-and-evolved). The level alone changes no look. Without a choice, a Buddy of level 30 that has never evolved is an infant. After its first evolution and after its second it has the evolved look, and after its third the ascended one. If the level falls, the look falls with the form, and it comes back with the level.

After `buddy look --form hatchling`, a Buddy that has ascended is drawn as an infant on this device, and `--form latest` brings its ascended look back.

**The six looks of version 0.6.0 are the evolved form, unchanged to the pixel.** An infant and an ascended look are new for each, 12 in all.

| Species | Infant | Evolved, as in 0.6.0 | Ascended |
| --- | --- | --- | --- |
| `sprout` | A seed that still sits in its husk, with one curled leaf | A seedling with a leaf | A crown of five leaves around a pink blossom, and small leaves at the feet |
| `ripple` | A dewdrop with a bent tip | A droplet with a curl | A wave whose crest breaks over its head, with light foam |
| `ember` | A spark with a small flame | A warm coal with a flame | A taller fire with two raised wings of fire and a glowing belly |
| `glint` | A tiny bell with a golden knob | A bell with a golden ring | A chime with a blue gem, small rods below it, and a golden halo ring around all of it |
| `pebble` | One pebble with a chip of stone on it | A stone balancing smaller stones | A small mountain: a peak and boulders around the face, with moss |
| `dragon` | A hatchling with buds of antlers and a stub of a tail | A little dragon | A long dragon with full antlers and whiskers that lies around a pearl |

The pet of `awakened` has the evolved look, and those of all forms after `ascended` the ascended one. What sets these forms apart is their effects.

**After the update, a species is drawn as an infant until its first [evolution](#ready-and-evolved),** at any level, where it had the evolved look before. Nothing else about that Buddy changes.

### The size of the pictures

All forms of a species have pictures of the same size as in version 0.6.0, 20 by 16 pixels. So the beach, the band of the mod and the sizes on the desktop stay as they are, and a Buddy grows inside its picture. These hold for every look:

- **An infant is clearly smaller** than the evolved look, with a big head and only a bud on it. What sits on its head rests on it, its raised arm is attached to it, and the "z"s of its nap rise from it.
- **An infant is still large enough to be seen.** Of the 320 pixels, it fills at least 55 while it is awake and at least 40 in a nap, and at most seven tenths of what the evolved look does. In an icon of 32 by 32 pixels, it covers more than a quarter.
- **The raised arm of an infant stands out.** It reaches the 15th column or farther, in the seventh row or below. Nothing else of the infant is drawn there while it is awake.
- **An ascended look fills the picture.** While it waves, its hand can be seen.
- **The three can be told apart at a glance,** and still be recognized as one species.
- **Each moves as a species does in version 0.6.0.** It breathes without losing a part of its face, turns its face toward the raised hand when it waves, and naps with closed eyes, lower than it stands. Nothing sticks out of the picture in any pose.

### How they are checked

A person looks at a contact sheet before the looks are released. The owner did on 2026-12-31, and found them fine. It is one picture with every species, art form and pose, on a light and on a dark background, at the real size and enlarged. [One command](../CONTRIBUTING.md#the-contact-sheet) makes it.

### Sheets of higher resolution

**Planned, as the last of the [slices](roadmap.md#the-slices-of-forms).** A species may also come with sprite sheets, one for each of its three art forms, with [the cells and rows of a pet of your own](agent-integration.md#the-files-of-a-pet). **The small looks above stay,** and both exist side by side:

| Where | What is drawn of a species with sheets |
| --- | --- |
| The pet on the desktop | The sheet |
| `buddy watch`, in a terminal that [shows images](decisions/030-images-in-the-live-view.md) | The sheet |
| `buddy watch` in blocks, and the band of the mod | The small look. A sheet that is shrunk to a pane [loses its face](decisions/030-images-in-the-live-view.md). |

- **The form picks the sheet** as for [a pet of your own](#a-sheet-for-a-form): that of the highest art form at or below the drawn one that has a sheet. If there is none, the small look is drawn.
- **A species without sheets is drawn from its small look everywhere,** as before. So sheets can come one species at a time. A sheet that cannot be drawn leaves the small look too.
- **The effects go around what is drawn,** so around the sheet where that shows. The species keeps its [color](#the-effects).
- **In the stream, a reader gets the small frames unless it asks for the sheets.** So a mod or a desktop pet from before sees no change.
- **The sheets are Buddy's own,** and hold nothing with a licence of its own. Each is made with a tool that makes images, following [the prompt for a pet](make-a-pet.md), and a person looks at it before it ships.

**Open:** which tool the art comes from, how much the sheets add to the program and its packages, whether the pictures in the stream for the desktop grow, and whether an infant and an ascended sheet can be kept consistent with the evolved one.

## A pet of your own

**It takes part as it is,** with the same forms, the same moments and the same effects. It evolves in the same way. If you like, it also changes its shape with its form, and has a color of your choice around it. All of this is implemented.

### A sheet for a form

**Implemented.** If you want it to change its shape too, give it more sheets. `pet.json` may name them in `forms`, by the key of the form:

```json
{
  "spritesheetPath": "spritesheet.png",
  "forms": { "evolved": "evolved.png", "ascended": "ascended.png" },
  "aura": "#66ccff"
}
```

- **The sheet of the highest form at or below the drawn one is used,** else the sheet of `spritesheetPath`. With the file above, an awakened pet has the sheet `evolved.png`. A hatchling always has the main one, that of `spritesheetPath`, whatever `forms` says of it.
- **Each has the same [layout](agent-integration.md#the-files-of-a-pet) and passes the same checks.** The folder is as [untrusted](decisions/006-your-own-pet.md#reading-it) as before: each file must be inside it, and nothing is converted. A key that Buddy does not know is skipped, and a `forms` that is no object counts as not there.
- **A sheet that cannot be read leaves the one of `spritesheetPath`,** and not that of a lower form. `buddy status` says why, while the form that is drawn asks for that sheet: `sheet of pet cat for the form Evolved not used: its sprite sheet is missing`. So do the menu of the desktop pet and `buddy look`, and `buddy watch` after you leave it, if that was so when it last read the pet. The stream has no `notice` for it, because the pet is drawn.
- **A pet whose main sheet cannot be drawn is not drawn in any form,** also if the sheet of the form is fine. The main sheet is the pet, and the others only change its shape. A species stands in then, as for [any pet that cannot be read](agent-integration.md#your-own-pet).
- **More sheets cost a view no more memory.** Beside the main sheet, which it checks, it reads only the one that it draws, and that is all it keeps. When the form that is drawn changes, open views go over to the next one, also those that were asked for this pet, and the stream goes on as after [a change of the look](integration-reference.md#a-look-that-changes). If the next form has the same sheet, no picture is sent again. Nor is one if the main sheet stood in for a broken one and the next form has the main sheet.
- **If `pet.json` cannot be read just then,** an open view keeps the sheet that it has, and goes over once it can.
- **Sheets never sync,** like all of the pet.

`buddy pet add SHEET --id NAME --form evolved` adds one to a pet that is there. Without such a pet, or if its main sheet cannot be drawn, it fails and writes nothing. `--id` is needed, because the name of the file would say little about whose sheet it is. The folder of the pet then holds the sheet, unchanged, as `evolved.png` or `evolved.webp`, and `pet.json` names it and stays as it was otherwise. The command asks before it replaces any file that is there, also one that no form names, as [`buddy pet add`](agent-integration.md#add-a-pet) does for a pet, and `--yes` agrees in advance. If the form had a sheet with another name, that file stays in the folder unused. If it has the same sheet already, nothing is written and nothing is asked. **It never replaces the file that `spritesheetPath` names.** If the main sheet of a pet made by hand is called `evolved.png`, the command fails, says why and changes nothing, until that file has another name. That holds with `--yes` too, and if `spritesheetPath` leads to that file through a link. A file that another form names is kept in the same way, also a `spritesheet.png` that `buddy pet add` without `--form` would replace. Of two calls at once, both sheets are kept: one waits for the other, for five seconds at most, and then fails and changes nothing. Once the sheet is there, the command says from which form on it shows, if the Buddy does not have that yet. It also chooses the pet as the look. Open views that follow the look then read the pet again, and show the new sheet if it is the one for their form. A view that was asked for this pet, with `--pet` or in the options of the mod, does not follow the look. It takes the new sheet when its form changes to one with another sheet than it draws, or when it starts again.

A key that no form has is refused with one line and exit code 1 before anything else, without repeating it, and so is `hatchling`, which has the main sheet: ``a hatchling always has the main sheet, which is added without `--form` ``. Both name the keys that can have a sheet.

**Replacing the main sheet of a pet keeps its `forms` and `aura`.** That is `buddy pet add` without `--form`. A version from before this feature drops both from `pet.json`, and the sheets then stay in the folder unused. From a folder that is added, only the main sheet is taken, [as for any pet](agent-integration.md#add-a-pet). With `--form`, that sheet becomes the one for the form.

ChatGPT and Codex should skip the keys that they do not know. That has to be tried. Buddy never writes into their pets.

[The prompt for a pet](make-a-pet.md#the-prompt) has a paragraph about sheets for forms and the color.

### The color of its effects

**Implemented.** It is the most common strong hue of the pet at rest.

- **Only the hue comes from the pet.** The color is always as bright and as strong, so that it can be seen by day and at night. A dark blue and a light blue pet have the same one.
- **Gray, black and white have no strong hue,** and neither have pale colors. A pet with nothing else gets the white of [`glint`](#the-effects).
- **What is transparent does not count.**
- **It is that of the sheet that is drawn,** so a form with a sheet in other colors has another one.

**`aura` in `pet.json` names another color,** as `#` and six hexadecimal digits, for every form. It is taken as it is, however dark or pale, but one that is nearly white [gets darker on the desktop](#the-effects). Anything else counts as not there, and no command says so. As Legendary, the pet has the gold of all.

## The effects

There are three, each with a strength from 0 to 3, and one moment. The three are implemented in `buddy watch` and on the desktop, for the form that is drawn. The burst is implemented on the desktop, and is only for that. **Visual effects go to the desktop pet from now on,** as [the owner decided](decisions/035-forms-by-level.md#who-decided). What `buddy watch` draws is final, and the mod draws none.

| Effect | What it is |
| --- | --- |
| `glow` | A still rim of light around the silhouette |
| `aura` | Slow wisps that rise around it |
| `particles` | A few motes that rise |
| `burst` | Light that moves away from the silhouette and dims, with a few sparks. Only on the desktop, for a second and a half, when the user [evolves](#evolve) the Buddy |

A form is one row of numbers:

| Form | `glow` | `aura` | `particles` | Colors |
| --- | --- | --- | --- | --- |
| `hatchling` | 0 | 0 | 0 | — |
| `evolved` | 1 | 0 | 0 | One |
| `awakened` | 1 | 1 | 0 | One |
| `ascended` | 2 | 2 | 0 | One |
| `ascended-2` | 2 | 2 | 1 | One |
| `ascended-3` | 3 | 3 | 2 | Two |
| `legendary` | 3 | 3 | 3 | Two, gold |

`Colors` are those of the aura and the particles. In both views, a stronger glow and a stronger aura reach farther, and more particles are more motes: 4, 7 or 10. The numbers may still be tuned. None may fall from one form to the next.

- **The numbers and the names of the forms are defined once.** Other programs get the names through `buddy status --json`, and the numbers through the [stream](#in-the-stream), and keep no table of their own.
- **The color** of a species is in the table below. For a pet of your own, it [comes from the pet](#the-color-of-its-effects), unless its `pet.json` names one. Legendary is gold for all.
- **The glow is a light tint of that color,** four fifths of the way to white, for a pet of your own too. In the color itself, a rim beside a pet of the same color looks like more of the pet, and its edge like a blur. As Legendary, this tint of the gold is only the first step around the pet, and the glow beyond it is the gold itself.
- **On the desktop, a pale glow has a faint shade of the main color of the form beyond its first step,** which fades out one step beyond the glow. There the pet can stand on anything, and on a light background the tint alone would hardly be seen. Two steps from the pet, the glow of `evolved` is then 45 or more apart from white and from black, for each species. Legendary has none, as its glow is gold there already, and neither has `buddy watch`.
- **On the desktop, a color that is nearly white gets darker,** as that of `glint`, of a pet of your own without a strong hue, or of one whose `aura` is so pale. It keeps its hue, and gets only as dark as it takes to show on a white desktop: 160 apart from white where it is faint, as in the shade, and 75 where it is dense, as in a mote. The rim stays as it is, so the sparks of a burst, which have its color, hardly show on white beside `glint`. The colors of the other species and of Legendary are far enough from white and stay the same, and so does `buddy watch`.
- **The first step around the pet belongs to the glow.** It is nearly opaque there and fades beyond. The wisps begin after it, so the outline stays clear. Only a mote, or a spark of the burst, may pass over it.
- **The rim can be told from the edge of the pet.** Beside at least 90 percent of the edge of a species, the two colors are 45 or more apart, by day and at night. That is the straight distance in red, green and blue, in which black and white are 442 apart. What is closer is small, such as the pale belly of `sprout` between its feet. That holds for every form. For a pet of your own, this is not checked: one that is nearly white all over has a rim close to its own color.
- **Where a form has two colors,** the second is a paler one of the same hue, halfway to white, also for the gold. Wisps are paler where they are dense, and motes are all pale.
- **An effect does not depend on what it surrounds.** It is worked out from the silhouette of the pet, the time, and the numbers and colors of the form only. It never changes a pixel of the pet. So a species and any pet of your own with the same silhouette have the same effect if they are given the same colors, and a new form or a new pet needs no new kind of effect.
- **The same silhouette, time and numbers give the same picture,** also for what looks random. For the burst, that is the time since it began.
- **The burst has the colors of the form,** the tint of the glow at its front and the main color behind it.

| Species | Color of its effects | Aura and particles | Glow |
| --- | --- | --- | --- |
| `glint` | The white of polished metal | `#e8f0fc` | `#fbfcff` |
| `sprout` | Leaf green | `#54be4c` | `#ddf2dc` |
| `ripple` | Water blue | `#3a86f6` | `#d8e7fe` |
| `ember` | Flame orange | `#ff7624` | `#ffe4d4` |
| `pebble` | Warm ochre | `#d48e28` | `#f7e9d4` |
| `dragon` | The jade green of its scales | `#46b084` | `#daf0e7` |
| All, as Legendary | Gold, and a paler one | `#ffc83c`, `#ffe39d` | `#fff4d8`, and `#ffc83c` beyond the first step |

Each can be told from the sand and the sea behind the pet at any time of day.

### In each view

Both views that draw them are implemented.

| View | How it draws them |
| --- | --- |
| `buddy watch` | The glow, the aura and the particles, and no burst. In the half blocks of the beach, behind the pet, and in front of the boats and the scenery. Bottles and all that is written stay in front. If the pet is [an image](decisions/030-images-in-the-live-view.md#how-it-is-drawn), they show through its transparent parts, because the cells below do. |
| The pet on the desktop | Behind the pet, in the room around it in which it also jumps and leans. The window has the same size as without effects. What reaches beyond it is left out, also while the pet jumps, and fades just before. Beside a species, its wisps and motes are whole pixels of it, and beside a pet of your own they are smooth. |
| Inside Claude Code | None. The pane has the title of the form that is drawn in text, so of the chosen one if there is a choice. The mod also shows [the look](#the-art-of-the-species) of that form. |

- **Nothing is drawn below the feet.**
- **The "z"s of a nap have no rim in `buddy watch`,** and stay in front of the effects.
- **Where a pet of your own is translucent,** the beach shows through it in blocks, without the effects. So no pixel of it differs with and without them.
- **Clicks go through the effects.** On the desktop, only [the pixels of the pet](../desktop/README.md#what-it-does) and its texts take the mouse.
- **On the desktop, the "z"s of a nap may have a rim too,** because the stream sends them as part of the picture.

### When they are quiet

A setting for less motion is not known to a terminal, so only the desktop follows it, and `buddy look --effects off` is there for `buddy watch`.

| When | What is left |
| --- | --- |
| A session waits | The glow |
| The pet naps | The glow |
| The pet on the desktop is gray, because the stream has ended or starts anew | The glow, gray too |
| The user gives the pet on the desktop [another size](../desktop/README.md#the-size) | As with reduced motion |
| `buddy watch` in a quiet pane, below 80 columns or 24 rows | Nothing |
| The system is set to reduce motion, on the desktop | The glow, and in place of the burst a still flash for as long |
| `buddy look --effects off` | Nothing, and no burst |

**A session that waits and a nap do not keep the burst from playing,** because the user has asked for it. The stream asks for it then too. A session that starts to wait does not cut it short either. The pet waves and shows the number at once, as always. The wisps and motes stay quiet as in the table.

**A burst that is cut short does not go on later.** That happens when the pet turns gray. `--effects off` does not cut it short. **While the pet is dragged, an evolution waits** with its burst and its name until the pet is dropped, and is forgotten if its form does not show then. If the effects were turned off by then, only the name shows. Around a chosen `hatchling`, the stream looks the same with the effects on and off, so there the burst plays all the same. If a new level came during the same drag, its text shows in place of the name while the burst still plays.

### In the stream

The [stream](integration-reference.md#the-stream) stays at version 1. All of it is implemented. **The type `form`** describes what is drawn:

```json
{"v":1,"type":"form","key":"ascended-3","title":"Ascended III","glow":3,"aura":3,"particles":2,"rim":"#daf0e7","halo":"#daf0e7","colors":["#46b084","#a2d7c1"]}
```

| Field | Meaning |
| --- | --- |
| `key`, `title` | Those of the form that is drawn: [the chosen one](#choose-a-form), else the one that the Buddy has |
| `glow`, `aura`, `particles` | The strengths. All are 0 while the effects are off, and the colors stay. |
| `rim`, `halo` | The color of the glow in the first step around the pet, and beyond it. They differ only as Legendary. |
| `colors` | Those of the aura and the particles, always two. They are equal in a form with one color. |
| `ready` | The forms that are ready, whichever is drawn, in the order of the levels, each with the `key` and `title` of the form and the `milestone` that names the evolution, such as `{"key":"ascended","title":"Ascended","milestone":"First Ascension"}`. The first is the next one, for the menu item. Left out if there is none. A `key` has 1 to 32 characters. A reader takes the entries before the first one that it cannot read, such as one whose `milestone` is empty or nothing but spaces and control characters, and goes on without any if the field is `null` or no list. |
| `milestone` | The name of the evolution, such as `First Ascension`, for the text of [the moment](#the-breakthrough). Only in the message that an evolution on this device brings, otherwise left out. |
| `burst` | `true` if the burst is to play, once and from now on. Only together with `milestone`, and left out with the effects off. |

- **It is sent only when it changes,** and before the first `state`. A new one comes before the `level` of the same moment.
- **Nothing moves in the stream.** The reader draws what moves, so the effects cost nothing more in the stream.

**Which message has `milestone`.** An evolution on this device is an `evolved` event that is in the log of this device, was written since the stream began, and gives the Buddy a higher form than any that it had before in this stream. So `buddy evolve` in a terminal will also play on a desktop pet that is open on the same device.

"Since the stream began" goes by the time in the event and the clock of the device, so an old event that comes back with a restored log is no moment. If the clock was set back after the stream began, an evolution may miss its moment.

- **Without `milestone` and `burst`** come the first `form` of a stream, one that changed with a sync from another device, and one that comes back with a level or a restored log. The new form is then drawn without a word.
- **If another Buddy counts from now on,** because an earlier hatch has arrived, its first `form` is like the first one of a stream. It has neither, and only its own forms are compared from then on.
- **Several evolutions between two looks at the logs** are one message with the last, and one burst.
- **A stream that starts anew right after a click** has not seen the evolution happen, so its moment is lost. [`Play again`](#play-it-again) is the way to see it.
- **With a chosen form,** the message is sent all the same, although the form that is drawn stays.
- **Nothing takes them back.** No message follows only because they are over, and the next `form` without them ends neither the text nor the burst.

**The type [`level`](integration-reference.md#the-stream)** tells of a rise:

| Field | Meaning |
| --- | --- |
| `milestone` | The name of the milestone, such as `First Ascension`. Only if `rose` is `true` and a milestone was crossed, otherwise left out. |
| `can_evolve` | `true` if the evolution of that milestone is ready now. Only together with `milestone`, and otherwise left out: also for Growth, and for a form that the Buddy has evolved to already. |

- **The first `level` of a stream has no `milestone`,** because it is never a rise.
- **The next message, about more XP in the same level, leaves it out,** as it says `false` for `rose`. That does not end the moment.
- **It never has a `burst`.** Builds of slices 1 to 3 sent one there, and no release did.
- **After the start, a `state` comes before the `level` of the same moment.** A `form` comes before both. So with an evolution and a new level between two looks at the logs, the level is the newer text.
- **`buddy` decides whether the burst plays.** A reader plays it when it is told to, and needs no rule of its own for when. How it looks with reduced motion is [up to the reader](#when-they-are-quiet).
- **Older readers skip the types and fields that they do not know,** and show no effects, or no mark. A newer reader with an older `buddy` names no milestone and draws neither. With a build of slices 1 to 3, it plays no burst.
- **A new look of a species comes right before its `form`,** as an ordinary frame. So a `burst` plays around the new look, and never around the old one. `still` follows it, and only if the form changes the pet at rest, so that the icon of the menu follows. `awakened` looks like `evolved`, so its evolution brings neither. The same goes for a form that is [chosen](#choose-a-form). While another form is chosen, an evolution brings neither, and its `burst` plays around the look of the chosen form.
- **When the form changes the sheet of a pet of your own,** its new pictures come before the `form` of the same moment too, and a `still` after it.
- **An older desktop pet or mod shows the new looks too,** because frames are only pixels, and their size stays.

### What they cost

**The strongest effects add about 9 kB/s to what `buddy watch` writes,** 7 percent in blocks and 5 as an image. The glow alone saves a little, because it hides some of the beach that moves and only changes with the pet. The wisps and motes move four times a second, and the beach ten times.

Measured on 2026-12-31 on macOS, with 80 columns and 24 rows at noon, over 22 seconds each after the first 8, as for [images](decisions/030-images-in-the-live-view.md#what-it-costs):

| Form | Glow, aura, particles | In blocks | As an image |
| --- | --- | --- | --- |
| Any, with the effects off | — | 124 kB/s | 165 kB/s |
| `evolved` | 1, 0, 0 | 122 kB/s | 161 kB/s |
| `awakened` | 1, 1, 0 | 125 kB/s | 164 kB/s |
| `ascended` | 2, 2, 0 | 129 kB/s | 168 kB/s |
| `ascended-2` | 2, 2, 1 | 129 kB/s | 169 kB/s |
| `ascended-3` | 3, 3, 2 | 133 kB/s | 172 kB/s |
| `legendary` | 3, 3, 3 | 133 kB/s | 173 kB/s |

- **How:** each view had a data directory of its own with made-up logs that reach the level, and a drawn test pet at rest, a block that fills most of its room. A program took the place of the terminal and answered that it can show images, or `--blocks` was given. All views ran side by side with a release build, so they drew the same waves. Two runs differed by at most 2 kB/s.
- **To repeat it,** run the command in [the contribution checks](../CONTRIBUTING.md#what-buddy-watch-writes). It makes the logs and the pet itself.
- **An image costs more here than blocks,** with and without effects. This pet hides much of the sea, and an image has the beach drawn behind it.

**On the desktop,** a picture with effects is drawn only when it differs from the last one:

| What there is | Pictures a second for the effects |
| --- | --- |
| No effect, or only the glow | None. They come with the pictures of the pet. |
| An aura or particles, beside a species | 4 |
| The same beside a pet of your own | 10 |
| A burst, while it plays | 30 |
| [The star](#on-the-desktop) | None. It is drawn once for its colors, and only moved for another look. |
| Any, while the system says that nobody sees the window | None |

Working out the strongest effects took 0.04 ms for a picture beside a species and 0.6 ms beside a pet of your own, and 1 ms with a burst. That was measured on 2026-12-31 in Node.js on a Mac mini with Apple M6, with an ellipse in place of the pet, as the average of 500 pictures. It leaves out reading the pet from its canvas and drawing the result, so **what the app takes of the processor** is more: with the effects of `ascended-3` [7 percent of one core beside a species and 18 beside a pet of your own](tried-live.md#in-sway-with-a-mouse), without a graphics card.

## The breakthrough

There are two moments. The first tells of the level, and the second is the evolution itself.

### When the level crosses a milestone

When that happens while a view is open, the [moment of the level](progression.md#where-it-shows) names the milestone for ten seconds. The level brings a text and [the mark](#how-a-user-learns-of-it), and no new form.

**In `buddy watch` and on the desktop, the text says what is ready:** `Level 30 · First Ascension ready`. Growth is `Level 5 · Growth`, and a milestone whose form the Buddy has evolved to already is named without `ready`. If another device's evolution arrives within the ten seconds, `ready` goes. The band and the pane of the mod say the same.

- **The rules of the moment stay.** The first level that a view sees is where it starts. Several levels at once are one moment, with the newest milestone among them. A level that was lost and comes back is no news.
- **Another level within the ten seconds has a moment of its own** in the place of the first one. If it crosses no milestone, no name is left.
- **Where the name does not fit beside the Buddy, it is `Level 30!`** as for a level without a milestone. In `buddy watch`, the name may cover no part of the Buddy. So no milestone shows at 40 columns, beside a species `Level 5 · Growth` needs 43, `Level 30 · First Ascension ready` 66 and `Level 100 · Legendary Ascension ready` 73, and the full beach has room for all. In the band of the mod, the name goes before the level does: `Level 30! ✦`.
- **The pet on the desktop goes on naming the size,** as in `Level 5 · Growth · medium size unlocked` or `Level 10 · Evolution ready · large size unlocked`. It also jumps, as for [every new level](../desktop/README.md#what-it-does).

### When the user evolves the Buddy

**Implemented.**

| View | What it shows |
| --- | --- |
| The pet on the desktop | The new form, at once, with the burst around it, and the name for ten seconds: `First Ascension` |
| `buddy watch` | The new form, at once, and the name for ten seconds in the place of the level. No animation, because [effects go to the desktop](decisions/035-forms-by-level.md#who-decided). In a pane without room for the name, only the form changes, and the level stays where it was. At 40 columns, `Evolution` and `Awakening` fit. |
| `buddy evolve` | [Its lines](#evolve) |
| Inside Claude Code | The name for ten seconds in the place of the level, and the title of the new form in the pane, below the level and the XP. A species has its [new look](#the-art-of-the-species) at once. Nothing moves for it. Without room for the name, the level stays. `/pet-evolve` answers with the lines of `buddy evolve`. |

- **It plays also while a session waits or the pet naps,** because the user asked for it. The bottles, the number and the wave stay as they are.
- **With the effects off,** the form changes and the name shows, without the burst. With reduced motion, there is [the still flash](#when-they-are-quiet).
- **Another evolution starts a new burst** and takes the place of the name. So the name is that of the form that shows.
- **The newer text wins** between an evolution and a level. If both come between two looks at the logs, it is that of the level.
- **If the form falls or changes** within the ten seconds, for example with a log that is gone, the name goes. If the form is back in time, so is the name. `buddy watch` goes by the form that the Buddy has, and the desktop pet and the mod by the one that is drawn, the only one that the stream tells. So there the name also goes if the user chooses another form meanwhile. That includes `buddy look --form latest`, which `buddy evolve` names if this device shows another form: whoever runs it within the ten seconds sees the new form, and the name ends.
- **Around [a chosen form](#choose-a-form),** the form that is drawn stays, and the name and the burst are the same.
- **Only the device where the user evolved the Buddy has the moment.** Others get the form with the next sync, without a burst and a name. A view that opens later shows the form and has no moment.

## Where forms show in commands

`buddy level` names the form and the next milestone:

```text
Level 12 · Evolved
6900 XP, 900 more for level 13
12100 more for Awakening at level 20
```

The other lines stay. At level 100 and above, there is no next milestone, and its line is missing. `buddy level --json` has `form`, the key, and `next_milestone` with its `name`, its `level` and `xp`, the total at which it starts, or `null`.

The form is the one that the Buddy has, whatever this device [shows](#choose-a-form). The next milestone follows the level. While an evolution is ready, there is one more line below that of the form:

```text
Level 30 · Awakened
Ready: First Ascension, with buddy evolve
```

If several are ready, it names the next one and how many there are besides: `Ready: Evolution and 2 more, with buddy evolve`. `buddy status` has the same line below that of the level. `buddy level --json` has `ready`, a list of all that are ready, in the order of the levels, each with the `key` and `title` of the form and the `milestone` that names the evolution. It is empty if there is none. It is a list and not only the next one, so that a program can say how many there are. It is the same as `ready` in the [`forms`](#choose-a-form) of `buddy status --json`.

If a form was chosen for this device, `buddy status` names it: ``Drawn in the form Evolved, which `buddy look` chose``.

## Limits

- The mod draws no effects.
- Two devices can show different forms until both have the latest logs and the same version.
- A pet of your own changes only its effects, unless it has [sheets for its forms](#a-sheet-for-a-form).
- Whoever writes logs by hand can have [any level](progression.md#honest-xp), and so any form.
- A device that gets an evolution by sync shows the new form without a word.
- An evolution whose stream starts anew in the same moment is not shown.
- An `evolved` event written by hand gives no form above the level.

## To be tried

- In a running Claude Code: how the mark and the names look in the band and the pane, on a terminal and in the desktop app, whether `/pet-evolve` typed during a turn runs after it, whether its answer stays out of what the model reads, and the way from the command to the name on screen. So far, only the test kit of Claude Code has drawn any of it, with a stand-in for `buddy evolve`.
- Whether a pet with `forms` in its `pet.json` still works in ChatGPT and Codex
- Whether the effects of `buddy watch` look good at night. By day, they were looked at in one real terminal, for each species. At night, only drawn pictures were, and the glow alone in a terminal.
- What the effects cost on the desktop on a Mac, in time of the processor, with the pet at rest. [On Linux without a graphics card](tried-live.md#in-sway-with-a-mouse), it was measured.
- The effects of the desktop pet on a light desktop of a Mac, at the small size, and with less motion. In Sway, [all of that was seen](tried-live.md#in-sway-with-a-mouse).
- Whether the star on the desktop is noticed
- `Play again` on a Mac, and whether a second is long enough for the look before. In Sway, [it was seen once](tried-live.md#in-sway-with-a-mouse).
- The item, the submenu `Form` and the burst of the desktop pet on Windows. On macOS and in Sway, [they were seen](tried-live.md#the-pet-on-the-desktop).
