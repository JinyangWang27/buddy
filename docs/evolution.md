# Evolution

**The names, the effects and the three looks of each species are implemented, and no release has them yet.** They are the first four of the [slices](roadmap.md#the-slices-of-forms) of this stage:

- [`buddy level`](#where-forms-show-in-commands) names the form of the level and the next milestone.
- `buddy status --json` has [`forms`](#choose-a-form) with `all`, `drawn`, `effects` and `why_not`.
- [The moment of the level](#the-breakthrough) names the milestone, and so does the field [`milestone`](#in-the-stream) in the stream.
- [The effects](#the-effects) are drawn around the Buddy in `buddy watch` and on the desktop, and on the desktop also [the burst](#the-breakthrough) at a milestone. The desktop pet has their numbers and colors from [the stream](#in-the-stream).
- [`buddy look --effects`](#choose-a-form) turns them off and on, and so does `Effects` in the menu of the desktop pet.
- [The art of the species](#the-art-of-the-species) is drawn in every view, and follows the [form](#the-forms).

**All else on this page is planned.** There is no choice of a form yet. [Decision 035](decisions/035-forms-by-level.md) has the reasons and who decided what. This page describes behavior and contracts and names no part of the code.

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
- **No view shows another form first.** The first picture of `buddy watch` and of `buddy frames` is of the right form, also for a pet with [sheets for its forms](#a-sheet-for-a-form).

### Choose a form

**`--effects` is implemented, and `--form` is planned.** Until then, the form follows the level.

| Command | Effect |
| --- | --- |
| `buddy look --form KEY` | Planned. Shows this form on this device, if it was reached |
| `buddy look --form level` | Planned. Follows the level again, as without any choice |
| `buddy look --effects off` | No effects on this device. The forms still change. |
| `buddy look --effects on` | Effects again, as without any choice |

- **The level is checked when you choose,** and not when the form is shown, as for [another species](domain-model.md#another-species). A form above the level is refused with the level that it needs, and nothing changes. A chosen form stays if the level falls later.
- **A chosen form stays when the level rises.** The moment tells of the milestone, and `buddy look --form level` shows it.
- **Both are kept in `form.json`** in the [data directory](architecture.md#data-directory), a file of a few bytes that never leaves the device. It is one JSON object, such as `{"effects":false}`. A field that is missing means no choice, so `--effects on` takes `effects` out. A field that Buddy does not know, for example from a later version, stays in its place with its value as it is written. If the file would get longer than 1024 bytes with `effects`, the command fails and changes nothing. The file is removed once no field is left. A chosen form will be the field `form` beside it, with the key.
- **They hold for whatever is drawn.** The [look](agent-integration.md#one-look-for-every-view) has its own file, `look.json`. So a new look and `buddy look --reset` change neither the form nor the effects, and the form and the effects never change the look.
- **Each is a command of its own.** `--effects` goes with no other option of `buddy look`. Without an option, `buddy look` also says that the effects are off, if they are.
- **A `form.json` that makes no sense counts as not there,** and `buddy status` says so. The same goes for a link, for anything else that is no file, and for one of more than 1024 bytes. Then the form follows the level, and the effects are on, also in an open view. Either command replaces it, unless it is a folder. If the system cannot read the file, or the data directory is away, both commands fail and change nothing, and an open view keeps what it has.
- **Every open view follows.** It does so within about half a second, also if it was asked for a pet or a species of its own.
- **A Buddy from before this feature** ignores the file, and shows what it always did.
- **`buddy watch` and `buddy frames` have no option for a form.** It would be a way around the level.

`buddy status --json` has a field `forms` for the menu of the desktop pet. `all`, `drawn`, `effects` and `why_not` are there. `chosen` is planned, and until then `drawn` is the form of the level:

| Field | Meaning |
| --- | --- |
| `all` | Every form in the order of the levels, each with `key`, `title`, `level` and `reached`, which is `true` or `false` |
| `chosen` | Planned. The key of the chosen form, or `null` if it follows the level |
| `drawn` | The key of the form that views draw |
| `effects` | `false` after `buddy look --effects off`, else `true` |
| `why_not` | One line that says why `form.json` does not count, or `null` if it does or is not there |

**Planned:** the menu of the desktop pet has a submenu `Form` with `Follow the level` and all forms, those that were not reached in gray and with their level, like the [sizes](../desktop/README.md#the-size). A check mark `Effects` turns them off and on. Both run `buddy look`, so every view on the device changes with them.

## The art of the species

**Implemented.** Each species has a look for each of the three art forms, awake, waving and napping, in `buddy watch`, inside Claude Code and on the desktop. They come with Buddy, are its own designs, and hold nothing with a licence of its own.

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

**After the update, a species below level 10 is drawn as an infant,** where it had the evolved look before. Nothing else about that Buddy changes.

### The size of the pictures

All forms of a species have pictures of the same size as in version 0.6.0, 20 by 16 pixels. So the beach, the band of the mod and the sizes on the desktop stay as they are, and a Buddy grows inside its picture. These hold for every look:

- **An infant is clearly smaller** than the evolved look, with a big head and only a bud on it. What sits on its head rests on it, its raised arm is attached to it, and the "z"s of its nap rise from it.
- **An ascended look fills the picture.** While it waves, its hand can be seen.
- **The three can be told apart at a glance,** and still be recognized as one species.
- **Each moves as a species does in version 0.6.0.** It breathes without losing a part of its face, turns its face toward the raised hand when it waves, and naps with closed eyes, lower than it stands. Nothing sticks out of the picture in any pose.

### How they are checked

A person looks at a contact sheet before the looks are released. That has not happened yet. It is one picture with every species, art form and pose, on a light and on a dark background, at the real size and enlarged. [One command](../CONTRIBUTING.md#the-contact-sheet) makes it.

## A pet of your own

**It takes part as it is,** with the same forms, the same moments and the same effects. That is implemented.

### A sheet for a form

**Planned.** Nothing in this part is there yet.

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
- **More sheets cost a view no more memory.** It needs only the one that it draws. When the form changes, open views go over to the next one, and the stream goes on as after [a change of the look](integration-reference.md#a-look-that-changes).
- **Sheets never sync,** like all of the pet.

`buddy pet add SHEET --id NAME --form evolved` adds one to a pet that is there. Without such a pet, it fails and writes nothing. The folder of the pet then holds the sheet, unchanged, as `evolved.png` or `evolved.webp`, and `pet.json` names it. The command asks before it replaces any file that is there, also one that no form names, as [`buddy pet add`](agent-integration.md#add-a-pet) does for a pet. **It never replaces the file that `spritesheetPath` names.** If the main sheet of a pet made by hand is called `evolved.png`, the command fails, says why and changes nothing, until that file has another name. Once the sheet is there, the command says from which level it shows, if that is not reached. It also chooses the pet as the look, and open views show the new sheet if it is the one for their form.

**Replacing the main sheet of a pet keeps its `forms` and `aura`.** That is `buddy pet add` without `--form`. A version from before this feature drops both from `pet.json`, and the sheets then stay in the folder unused. From a folder that is added, only the main sheet is taken, as [today](agent-integration.md#add-a-pet).

ChatGPT and Codex should skip the keys that they do not know. That has to be tried. Buddy never writes into their pets.

[The prompt for a pet](make-a-pet.md) gets a paragraph about sheets for forms once this is there.

### The color of its effects

**Implemented.** It is the most common strong hue of the pet at rest.

- **Only the hue comes from the pet.** The color is always as bright and as strong, so that it can be seen by day and at night. A dark blue and a light blue pet have the same one.
- **Gray, black and white have no strong hue,** and neither have pale colors. A pet with nothing else gets the white of [`glint`](#the-effects).
- **What is transparent does not count.**

**Planned:** `aura` in `pet.json` names another color, as `#` and six hexadecimal digits. Anything else counts as not there.

## The effects

There are three, each with a strength from 0 to 3, and one moment. All are implemented: the three in `buddy watch` and on the desktop, the burst only on the desktop. **Visual effects go to the desktop pet from now on,** as [the owner decided](decisions/035-forms-by-level.md#who-decided). What `buddy watch` draws is final, and the mod draws none.

| Effect | What it is |
| --- | --- |
| `glow` | A still rim of light around the silhouette |
| `aura` | Slow wisps that rise around it |
| `particles` | A few motes that rise |
| `burst` | Light that moves away from the silhouette and dims, with a few sparks. Only on the desktop, once at a [breakthrough](#the-breakthrough), for a second and a half |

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
- **The color** of a species is in the table below. For a pet of your own, it [comes from the pet](#the-color-of-its-effects). Legendary is gold for all.
- **The glow is a light tint of that color,** four fifths of the way to white, for a pet of your own too. In the color itself, a rim beside a pet of the same color looks like more of the pet, and its edge like a blur. As Legendary, this tint of the gold is only the first step around the pet, and the glow beyond it is the gold itself.
- **On the desktop, a pale glow has a faint shade of the main color of the form beyond its first step,** which fades out one step beyond the glow. There the pet can stand on anything, and on a light background the tint alone would hardly be seen. Two steps from the pet, the glow of `evolved` is then 45 or more apart from white and from black, for each species but `glint`, whose color is nearly white itself. Legendary has none, as its glow is gold there already, and neither has `buddy watch`.
- **The first step around the pet belongs to the glow.** It is nearly opaque there and fades beyond. The wisps begin after it, so the outline stays clear. Only a mote, or a spark of the burst, may pass over it.
- **The rim can be told from the edge of the pet.** Beside at least 90 percent of the edge of a species, the two colors are 45 or more apart, by day and at night. That is the straight distance in red, green and blue, in which black and white are 442 apart. What is closer is small, such as the pale belly of `sprout` between its feet. That holds for every form. For a pet of your own, this is not checked: one that is nearly white all over has a rim close to its own color.
- **Where a form has two colors,** the second is a paler one of the same hue, halfway to white, also for the gold. Wisps are paler where they are dense, and motes are all pale.
- **An effect does not depend on what it surrounds.** It is worked out from the silhouette of the pet, the time, and the numbers and colors of the form only. It never changes a pixel of the pet. So a species and any pet of your own with the same silhouette have the same effect if they are given the same colors, and a new form or a new pet needs no new kind of effect.
- **The same silhouette, time and numbers give the same picture,** also for what looks random. For the burst, that is the time since it began.
- **The burst has the colors of the form,** the tint of the glow at its front and the main color behind it. The one of Growth has them too, although the form has no other effect.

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
| Inside Claude Code | None. The mod will show the art of the form and name the form in text. |

- **Nothing is drawn below the feet.**
- **The "z"s of a nap have no rim in `buddy watch`,** and stay in front of the effects.
- **Where a pet of your own is translucent,** the beach shows through it in blocks, without the effects. So no pixel of it differs with and without them.
- **Clicks go through the effects.** On the desktop, only [the pixels of the pet](../desktop/README.md#what-it-does) and its texts take the mouse.
- **On the desktop, the "z"s of a nap may have a rim too,** because the stream sends them as part of the picture.

### When they are quiet

All of it is implemented. A setting for less motion is not known to a terminal, so only the desktop follows it, and `buddy look --effects off` is there for `buddy watch`.

| When | What is left |
| --- | --- |
| A session waits | The glow, and no burst |
| The pet naps | The glow, and no burst |
| The pet on the desktop is gray, because the stream has ended or starts anew | The glow, gray too |
| The user gives the pet on the desktop [another size](../desktop/README.md#the-size) | As with reduced motion |
| `buddy watch` in a quiet pane, below 80 columns or 24 rows | Nothing |
| The system is set to reduce motion, on the desktop | The glow, and in place of the burst a still flash for as long |
| `buddy look --effects off` | Nothing, and no burst |

**A burst that is cut short does not go on later,** as when a session starts to wait while it plays. `--effects off` does not cut it short: the stream does not tell why the strengths are 0, so it plays to its end.

### In the stream

**Implemented: the type `form`.** The [stream](integration-reference.md#the-stream) stays at version 1 and has one more type, which describes what is drawn:

```json
{"v":1,"type":"form","key":"ascended-3","title":"Ascended III","glow":3,"aura":3,"particles":2,"rim":"#daf0e7","halo":"#daf0e7","colors":["#46b084","#a2d7c1"]}
```

| Field | Meaning |
| --- | --- |
| `key`, `title` | Those of the form that is drawn |
| `glow`, `aura`, `particles` | The strengths. All are 0 while the effects are off, and the colors stay. |
| `rim`, `halo` | The color of the glow in the first step around the pet, and beyond it. They differ only as Legendary. |
| `colors` | Those of the aura and the particles, always two. They are equal in a form with one color. |

- **It is sent only when it changes,** and before the first `state`. A new one comes before the `level` that brings it, so that the burst has its colors.
- **After the start, a `state` comes before the `level` of the same moment.** The answer that ends a wait can cross a milestone, and so can what wakes the Buddy. A reader knows then that nothing is quiet any more when it is told to play the burst.
- **Nothing moves in the stream.** The reader draws what moves, so the effects cost nothing more in the stream.
- **It tells of no breakthrough.** With a [chosen form](#choose-a-form), nothing about it will change at a milestone, and Growth has no form.

**Implemented: the field `milestone`** in the type [`level`](integration-reference.md#the-stream), which tells of a rise, **and the field `burst`** beside it.

| Field | Meaning |
| --- | --- |
| `milestone` | The name of the milestone, such as `First Ascension`. Only if `rose` is `true` and a milestone was crossed, otherwise left out. |
| `burst` | `true` if the burst is to play. Only together with `milestone`, and otherwise left out: also while a session waits, while the Buddy naps and with the effects off. |

- **The first `level` of a stream has no `milestone`,** because it is never a rise.
- **The next message, about more XP in the same level, leaves it out,** as it says `false` for `rose`. That does not end the moment.
- **Older readers skip the field.** A newer reader with an older `buddy` names no milestone.
- **`burst` is left out where `milestone` is.** The next message does not end the burst either.
- **`buddy` decides whether the burst plays.** A reader plays it when it is told to, and needs no rule of its own for when. How it looks with reduced motion is [up to the reader](#when-they-are-quiet).
- **Older readers skip `form` and `burst` too,** and show no effects. Neither does a newer one with an older `buddy`.

**Implemented, with the art of the species:** `still` is sent again when the form changes the pet at rest, so that the icon of the menu follows. An older desktop pet or mod shows that art too, because frames are only pixels.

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
| A burst | 30 |
| Any, while the system says that nobody sees the window | None |

Working out the strongest effects took 0.04 ms for a picture beside a species and 0.6 ms beside a pet of your own, and 1 ms with a burst. That was measured on 2026-12-31 in Node.js on a Mac mini with Apple M6, with an ellipse in place of the pet, as the average of 500 pictures. It leaves out reading the pet from its canvas and drawing the result, so **what the app takes of the processor is [not measured](#to-be-tried).**

## The breakthrough

When the level crosses a milestone while a view is open, the [moment of the level](progression.md#where-it-shows) names it for ten seconds: `Level 30 · First Ascension`. That is implemented:

- **The rules of the moment stay.** The first level that a view sees is where it starts. Several levels at once are one moment, with the newest milestone among them. A level that was lost and comes back is no news.
- **Another level within the ten seconds has a moment of its own** in the place of the first one. If it crosses no milestone, no name is left.
- **Where the name does not fit beside the Buddy, it is `Level 30!`** as for a level without a milestone. In `buddy watch`, the name may cover no part of the Buddy. So no name shows at 40 columns, `Level 5 · Growth` needs about 43, `Level 30 · First Ascension` about 58, and the full beach has room for all. In the band of the mod, the name goes before the level does.
- **The pet on the desktop goes on naming the size,** as in `Level 5 · Growth · medium size unlocked`.

What is drawn then is implemented:

- **The new form is drawn at once,** in every view. On the desktop, the burst plays around it, and `buddy watch` and the mod have none. Growth has a burst too, and no new form. So will a milestone while another form is [chosen](#choose-a-form).
- **Another level does not end the burst,** although it ends the text. Another milestone starts a new one.
- **A session that waits comes first.** Then there is no burst, also not later. The new form is drawn all the same. That holds for a nap too, as when the logs of another device bring the level.

## Where forms show in commands

`buddy level` names the form of the level and the next milestone:

```text
Level 12 · Evolved
6900 XP, 900 more for level 13
12100 more for Awakening at level 20
```

The other lines stay. At level 100 and above, there is no next milestone, and its line is missing. `buddy level --json` has `form`, the key, and `next_milestone` with its `name`, its `level` and `xp`, the total at which it starts, or `null`. Both go by the level. Once another form can be chosen for a device, they still will.

`buddy status --json` has [`forms`](#choose-a-form). Once a form can be chosen, `buddy status` names it.

## Limits

- The mod draws no effects.
- Two devices can show different forms until both have the latest logs and the same version.
- A pet of your own changes only its effects. Sheets for its forms are planned.
- Whoever writes logs by hand can have [any level](progression.md#honest-xp), and so any form.

## To be tried

- Whether a pet with `forms` in its `pet.json` still works in ChatGPT and Codex
- Whether the effects of `buddy watch` look good at night. By day, they were looked at in one real terminal, for each species. At night, only drawn pictures were.
- Whether they can be told from a light and a dark desktop. So far, only pictures that a script drew on light and dark gray were looked at. Beside `glint`, the glow can hardly be told from white. [Issue 152](https://github.com/JinyangWang27/buddy/issues/152) has both, and what else was not tried in the running app.
- What the effects cost on the desktop, in time of the processor, with the pet at rest
