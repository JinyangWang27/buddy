# 021 — One look for all views of a device

**Status** Accepted. Extends [decision 006](006-your-own-pet.md).

Each view was asked by itself which pet to draw: `buddy watch` by `--pet` and `--species`, the mod by its options in `/config`, and the [strip](009-strip-beside-sessions.md#removed), which has since been removed, not at all. So a cat could sit above the prompt and a dragon in the strip, and with two pets of your own the strip could show neither. A desktop pet would have added one more place to choose.

## Decision

**`buddy look` sets one look for the device, and every view that was not asked for something else draws it.** It is a pet of your own, a species, or the species of the hatched Buddy.

- **The order** is: what this view was asked for, the look of the device, the only pet of your own that can be read, the species of the hatched Buddy. The last two are the rule from before, so nothing changes for whoever never runs `buddy look`. The order stands in one place, `choice`, for every view.
- **It is no part of the identity.** The name, the species and the level belong to the Buddy, come from the event logs and are the same on every device. The look is a file in the data directory, `look.json`, and never leaves the device. The pets it can name do not leave it either.
- **A species stands in for a pet that cannot be read, and never another pet.** That was so for `--pet` and is so for the look. A `look.json` that makes no sense counts the same way, and the reason is told.
- **`buddy look --pet` refuses a pet that cannot be read,** and the look stays as it was. At that moment somebody is there to read why.
- **Open views follow.** They look at the file as often as at the event logs. A pet is only read again if the file changed. It holds the time of the choice, so choosing the same pet again reads it again, for example after its sheet was repaired. If it cannot be read for a while, they keep what they draw.

## The options of the mod stay

They are now the choice for Claude Code alone and come before the look. Whoever has set one keeps seeing what they set. By default the mod asks `buddy frames` for nothing, so it follows the look without any change, also in a version from before it.

The option "Species" keeps its value `hatched` for "ask for nothing", although it now means the look. Another name would make the saved settings of users invalid.

## The stream

It stays at version 1. After a change it goes on with frames, or with the pictures of the new pet, which have the same numbers. They replace those a reader has, so its memory does not grow with every change. A notice about a pet that is drawn after all is taken back by one with an empty text. A mod from before this shows an empty line for that in the terminal, and goes on without a pet in the desktop app until the next session. A new type of message would not help it: it would skip that, and the old reason would stay as well.

## What was not chosen

- **Writing the options of the mod from the command line.** They belong to Claude Code, exist once for every config directory, and a strip has none.
- **An event in the logs.** The look would follow to devices that do not have the pet.
- **A name without an option,** as in `buddy look dragon`. A pet of your own may be called `dragon` too.
- **Ending the stream when the look changes,** so that the mod starts it again. The band would say for a second that `buddy frames` stopped.
