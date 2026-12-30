# Evolution

**Nothing on this page is implemented.** It is the specification of a planned stage. The [roadmap](roadmap.md#the-slices-of-forms) has its slices, and [decision 035](decisions/035-forms-by-level.md) the reasons and who decided what.

The [level](progression.md#level) that a Buddy has reached gives it a form. A species is drawn in three art forms: infant, evolved and ascended. Every pet, also [one of your own](agent-integration.md#your-own-pet) without any new artwork, gets effects that grow with the form. You may show any form that was reached.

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

- **The milestone is what the [moment](#the-breakthrough) says,** and the title is what menus show. **A key never changes,** because files hold it. No form may be called `level`, which has [a meaning of its own](#choose-a-form).
- **Growth has no form.** At level 5, the pet on the desktop grows to its medium size, as it does today. Nothing else would look different.
- **The [sizes and the other species](progression.md#what-a-level-unlocks) stay at their levels.**
- **The form follows from the level** and is never stored. Devices that hold the same logs agree. One that has not synced yet shows the form of its own logs.
- **If the level falls, the form falls too,** for example with a lost log or a new rule set. So it does if the logs [cannot be read](domain-model.md#what-cannot-be-read) when a view opens, which says `some logs unread` then.
- **No view shows a wrong form first.** `buddy watch` and `buddy frames` read the logs before they draw. They read a pet of your own before that today, which has to change places, because the level decides which [sheet](#a-sheet-for-a-form) is read.

### Choose a form

| Command | Effect |
| --- | --- |
| `buddy look --form KEY` | Shows this form on this device, if it was reached |
| `buddy look --form level` | Follows the level again, as without any choice |
| `buddy look --effects off` | No effects on this device. The forms still change. |
| `buddy look --effects on` | Effects again, as without any choice |

- **Only the command checks the level,** and no reader does, as for [another species](domain-model.md#another-species). A form above the level is refused with the level that it needs, and nothing changes. A chosen form stays if the level falls later.
- **A chosen form stays when the level rises.** The moment tells of the milestone, and `buddy look --form level` shows it.
- **Both are kept in `form.json`** in the [data directory](architecture.md#data-directory), a file of a few bytes that never leaves the device. If the form follows the level and the effects are on, there is nothing to keep, and the file is removed.
- **They hold for whatever is drawn.** The [look](agent-integration.md#one-look-for-every-view) has its own file, `look.json`. So a new look and `buddy look --reset` change neither the form nor the effects, and the form and the effects never change the look.
- **A `form.json` that makes no sense counts as not there,** and `buddy status` says so. Then the form follows the level, and the effects are on. Either command replaces it.
- **Every open view follows.** It reads the file as often as the logs, also if it was asked for a pet or a species of its own.
- **A Buddy from before this feature** never looks at the file, and shows what it always did.
- **`buddy watch` and `buddy frames` have no option for a form.** It would be a way around the level. Tests use logs that are made up.

`buddy status --json` gets a field `forms` for the menu of the desktop pet:

| Field | Meaning |
| --- | --- |
| `all` | Every form in the order of the levels, each with `key`, `title`, `level` and `reached`, which is `true` or `false` |
| `chosen` | The key of the chosen form, or `null` if it follows the level |
| `drawn` | The key of the form that views draw |
| `effects` | `false` after `buddy look --effects off`, else `true` |

The menu of the desktop pet has a submenu `Form` with `Follow the level` and all forms, those that were not reached in gray and with their level, like the [sizes](../desktop/README.md#the-size). A check mark `Effects` turns them off and on. Both run `buddy look`, so every view on the device changes with them.

## The art of the species

Each species has one `Look` for each art form: what sits on the head, the body, the nap and the colors, as letters in the source. There are no image files, no new dependency and nothing with a licence of its own.

**The six looks of today become the evolved form, unchanged.** A test holds the first five of them to the pixel. An infant and an ascended look are new for each, 12 in all.

| Species | Infant | Evolved, as today | Ascended |
| --- | --- | --- | --- |
| `sprout` | A seed with one curled leaf | A seedling with a leaf | A sapling spirit in blossom |
| `ripple` | A dewdrop | A droplet with a curl | The crest of a wave |
| `ember` | A spark | A warm coal with a flame | A flame with wings of fire |
| `glint` | A tiny bell | A bell with a golden ring | A chime with a halo ring |
| `pebble` | One pebble | A stone balancing smaller stones | A small mountain of stones with moss |
| `dragon` | A hatchling with buds of antlers and a stub of a tail | A little dragon | A long dragon with full antlers, whiskers and a pearl |

These are directions, to be refined when they are drawn. All designs are Buddy's own.

**After the update, a species below level 10 is drawn as an infant,** where it had today's look before. Nothing else about that Buddy changes.

### The canvas

It stays at 20 by 16 pixels for all forms. The beach, the band of 8 rows in the mod and the whole pixels of the desktop pet go by it. A look has 5 rows for the head and 11 for the body, of 16 columns each. The last four columns belong to the raised arm.

- **An infant is clearly smaller,** with a big head and only a bud on it. Today, what sits on the head always begins 11 rows above the feet, and the arm at column 13, three rows above them. On a smaller body, the bud would float and the arm would be loose. So a look has to say how high its body is and where its shoulder is. The "z"s of a nap start at a fixed place too, and may have to come lower.
- **An ascended look uses the whole canvas.** The last four columns are free in the five rows of the head and in the three lowest rows. In between is the arm while the Buddy waves. It lies behind the body, so anything there would hide the wave. All the new room is on the right, because a look begins at the left edge.
- **A look may have up to two more colors.** The keys for skin, eyes and cheeks keep their meaning, because the turned head and the nap go by them.
- **Every look keeps the rules of today:** the row that breathing hides has no part of the face, the hand reaches farther right than the body, the face has room to turn by two pixels, and the nap lies lower than the same look stands, with closed eyes. Tests check every look for these, for its size and for its keys.

### How they are drawn

An agent draws them and looks at them, as in [the prompt for a pet](make-a-pet.md). A test that runs only when asked writes a contact sheet from the same looks: a PNG with every species, art form and pose, on a light and on a dark background, at the real size and enlarged. The `png` crate that Buddy has already can write it. A person looks at the sheet before the looks are merged.

## A pet of your own

**It takes part as it is,** with the same forms, the same moments and the same effects.

### A sheet for a form

If you want it to change its shape too, give it more sheets. `pet.json` may name them in `forms`, by the key of the form:

```json
{
  "spritesheetPath": "spritesheet.png",
  "forms": { "evolved": "evolved.png", "ascended": "ascended.png" },
  "aura": "#66ccff"
}
```

- **The sheet of the highest form at or below the drawn one is used,** else the sheet of `spritesheetPath`. With the file above, an awakened pet has the sheet `evolved.png`.
- **Each has the same [layout](agent-integration.md#the-files-of-a-pet) and passes the same checks.** The folder is as [untrusted](decisions/006-your-own-pet.md#reading-it) as before: each file must be inside it, and nothing is converted. A key that Buddy does not know is skipped.
- **A sheet that cannot be read leaves the one of `spritesheetPath`,** and `buddy status` says why.
- **Of these sheets, only the one that is drawn is decoded.** Reading one takes about 25 MB of memory. A view reads the next one when the form changes, and sends its pictures as after [a change of the look](integration-reference.md#a-look-that-changes).
- **Sheets never sync,** like all of the pet.

`buddy pet add SHEET --id NAME --form evolved` adds one to a pet that is there. Without such a pet, it fails and writes nothing. It writes the sheet as `evolved.png` or `evolved.webp` and then names it in `pet.json`. It asks before it replaces a sheet for that form, like [`buddy pet add`](agent-integration.md#add-a-pet) does today, and says from which level the sheet shows if that is not reached. Then it chooses the pet as the look, so that open views read it again.

**`buddy pet add` without `--form` replaces only the sheet of `spritesheetPath`.** It keeps `forms` and `aura` in the `pet.json` that is there. Today it writes a `pet.json` with nothing but `spritesheetPath`, so a version from before this drops both. The sheets then stay in the folder unused. From a folder that is added, only the main sheet is taken, as today.

ChatGPT and Codex should skip the keys that they do not know. That has to be tried. Buddy never writes into their pets.

[The prompt for a pet](make-a-pet.md) gets a paragraph about sheets for forms once this is there.

### The color of its effects

It is the most common strong hue of the pet at rest. `aura` in `pet.json` names another one, as `#` and six hexadecimal digits. Anything else counts as not there.

## The effects

There are three, each with a strength from 0 to 3, and one moment:

| Effect | What it is |
| --- | --- |
| `glow` | A still, soft rim around the silhouette |
| `aura` | Slow wisps that rise around it |
| `particles` | A few motes that rise or circle |
| `burst` | Once at a [breakthrough](#the-breakthrough), for about a second and a half |

A form is one row of numbers:

| Form | `glow` | `aura` | `particles` | Colors |
| --- | --- | --- | --- | --- |
| `hatchling` | 0 | 0 | 0 | — |
| `evolved` | 1 | 0 | 0 | One |
| `awakened` | 1 | 1 | 0 | One |
| `ascended` | 2 | 2 | 0 | One |
| `ascended-2` | 2 | 2 | 1 | One |
| `ascended-3` | 3 | 3 | 2 | Two |
| `legendary` | 3 | 3 | 3 | Gold |

The numbers may be tuned once they are seen. None may fall from one form to the next.

- **This table and the names of the forms are in the domain code of the CLI only.** Views get the numbers.
- **The color** is that of the element of a species, and the green of its scales for the dragon, which belongs to no element. For a pet of your own, it [comes from the pet](#the-color-of-its-effects). Legendary is gold for all.
- **An effect does not know what it surrounds.** It is a function of the silhouette, which is the pixels that are drawn, the time and the numbers. It never reads the colors of a sprite and never changes a pixel of it. So a new form or effect changes no sprite, and a new pet no effect.
- **The time comes from outside,** and what looks random follows from the position. The same time gives the same picture.

### In each view

| View | How it draws them |
| --- | --- |
| `buddy watch` | In the half blocks of the beach, behind the pet, and in front of the boats and the scenery. Bottles and all that is written stay in front. If the pet is [an image](decisions/030-images-in-the-live-view.md#how-it-is-drawn), they show through its transparent parts, because the cells below do. |
| The pet on the desktop | In its page, on a layer behind the pet. The window stays as it is, so the effects have the room of the [motions](../desktop/README.md#add-a-motion): 2 units on each side and 3.5 above, where 16 units are the height of the pet. What reaches beyond is cut off, also while the pet jumps. |
| Inside Claude Code | None at first. The mod shows the art of the form and names the form in text. A third way to draw effects, in 20 by 8 cells, is not worth it yet. |

- **Nothing is drawn below the feet.**
- **Clicks go through the effects.** On the desktop, only [the pixels of the pet](../desktop/README.md#what-it-does) and its texts take the mouse, and the app gets those from the stream.
- **On the desktop, the "z"s of a nap have a rim too,** because they are part of the picture there.

### When they are quiet

| When | What is left |
| --- | --- |
| A session waits | The glow |
| The pet naps | The glow |
| `buddy watch` in a quiet pane, below 80 columns or 24 rows | Nothing |
| The system is set to reduce motion, on the desktop | The glow, and in place of the burst a still flash with the text |
| `buddy look --effects off` | Nothing, and no burst |

### In the stream

The [stream](integration-reference.md#the-stream) stays at version 1 and gets one more type, `form`:

```json
{"v":1,"type":"form","key":"ascended-3","title":"Ascended III","glow":3,"aura":3,"particles":2,"colors":["#46b084","#f4e8be"],"rose":false}
```

| Field | Meaning |
| --- | --- |
| `key`, `title` | Those of the form that is drawn |
| `glow`, `aura`, `particles` | The strengths. All are 0 while the effects are off. |
| `colors` | Always two. They are equal in a form with one color. |
| `rose` | `true` if a [breakthrough](#the-breakthrough) has just come and the burst is to play. Never in the first message, while a session waits, or with the effects off. A later `false` does not end the burst. |

- **It is sent only when it changes,** and before the first `state`. The reader draws what moves, so the effects cost nothing more in the stream.
- **`level` gets a field `milestone`** with the name, only if `rose` is `true` there and a milestone was crossed. Growth has no form, so `form` alone could not tell its name.
- **`still` is sent again when the form changes the pet at rest,** so that the icon of the menu follows.
- **Older readers skip the type and the field.** An older desktop pet or mod shows the new art, because frames are only pixels, and no effects. A newer one with an older `buddy` shows neither.

### What they cost

It is measured before it ships, as for [images](decisions/030-images-in-the-live-view.md#what-it-costs): the bytes per second of `buddy watch` with 80 columns and 24 rows, without effects and with each strength of the aura, in blocks and as an image.

## The breakthrough

When the level crosses a milestone while a view is open, the [moment of the level](progression.md#where-it-shows) names it for ten seconds: `Level 30 · First Ascension`. The new form is drawn at once, and the burst plays around it. Growth has a burst too, and no new form.

- **The rules of the moment stay.** The first level that a view sees is where it starts. Several levels at once are one moment, with the newest milestone among them. A level that was lost and comes back is no news.
- **A session that waits comes first.** Then there is no burst, also not later. The new form is drawn all the same.
- **Where the name does not fit, it is `Level 30!`** as today. The longest one takes 33 columns, and in a pane of 40 the Buddy stands below it. So `buddy watch` names the milestone only where that ends right of the Buddy. The band of the mod drops the name before the level.
- **The pet on the desktop goes on naming the size,** as in `Level 5 · Growth · medium size unlocked`.

## Where forms show in commands

`buddy level` names the form of the level and the next milestone:

```text
Level 12 · Evolved
6900 XP, 900 more for level 13
12100 more for Awakening at level 20
```

The other lines stay. At level 100 and above, there is no next milestone, and its line is missing. `buddy level --json` gets `form`, the key, and `next_milestone` with its `name`, its `level` and `xp`, the total at which it starts, or `null`. Both go by the level, also if another form was chosen for this device.

`buddy status` names the form if one was chosen, and `buddy status --json` has [`forms`](#choose-a-form).

## Limits

- The mod draws no effects.
- Two devices can show different forms until both have the latest logs and the same version.
- A pet of your own without sheets for its forms changes only its effects.
- Whoever writes logs by hand can have [any level](progression.md#honest-xp), and so any form.

## To be tried

- Whether a pet with `forms` in its `pet.json` still works in ChatGPT and Codex
- Whether the effects can be told from the beach at night and at noon, and on a light and a dark desktop
- What the effects cost on the desktop, in time of the processor, with the pet at rest
