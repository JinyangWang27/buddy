# Architecture

Buddy is one Rust package with one binary. Hooks write events, `buddy watch`, `buddy frames`, `buddy open`, `buddy line`, `buddy level` and `buddy status` read them, and no service runs in between. If [sync](sync.md) is set up, hooks and views start short background runs of `buddy sync`, which exchange copies of the logs with other devices. A [mod](agent-integration.md#inside-claude-code), a plugin that draws inside Claude Code, shows what `buddy frames` sends and calls `buddy open`. [`buddy connect`](agent-integration.md#set-it-up) adds the hooks to the settings of a host, and takes no part after that. [`buddy tokens`](tokens.md) asks another program, ccusage, each time. Once the user has turned that on, it writes the count of each day as an event, and adds up those of all devices.

```mermaid
flowchart LR
    Host[Claude Code, Codex or another agent] -->|payload on stdin| Hook[buddy hook]
    Hook -->|append| Own[events/this-device.jsonl]
    Own --> Fold[Fold]
    Own -->|copy| Sync[buddy sync]
    Hook -.->|starts| Sync
    Watch -.->|starts| Sync
    Frames -.->|starts| Sync
    Open -.->|starts| Sync
    Sync <-->|git| Remote[private repository]
    Sync -->|checked copy| Other
    Other[events/other-device.jsonl] --> Fold
    Fold --> Watch[buddy watch]
    Watch -->|opened| Own
    Fold --> Frames[buddy frames]
    Frames -->|pixels and state| Mod[mod in Claude Code]
    Hook -->|pane| Panes[panes.json]
    Panes --> Watch
    Watch -->|focus| Terminal[Rex, tmux, cmux, iTerm2, Terminal, Ghostty or Windows Terminal]
    Mod -->|button or command| Open[buddy open]
    Fold --> Open
    Fold --> Level[buddy level, status and line]
    Hatch[buddy hatch] -->|hatched| Own
    Rename[buddy rename] -->|renamed| Own
    Species[buddy species] -->|transformed| Own
    Evolve[buddy evolve] -->|evolved| Own
    Used[buddy tokens] -->|used| Own
    Fold --> Used
    Hatch -.->|starts| Sync
    Rename -.->|starts| Sync
    Species -.->|starts| Sync
    Evolve -.->|starts| Sync
    Used -.->|starts| Sync
    Panes --> Open
    Open -->|opened| Own
    Open -->|focus| Terminal
```

## The groups

Every module is in a group, by what it is for, or is one of the four files beside the groups. A group is a file in `src/` with a folder beside it, such as `src/store.rs` and `src/store/`. To find the place for a change, look for what it is about:

| Group | What it is for | May use | What belongs there, for example |
| --- | --- | --- | --- |
| [`base`](#base) | What any program needs: files, output, text, names, time and IDs, other processes | No other module | A way to replace a file that has nothing to do with what is in it |
| [`events`](#events) | What happened in the sessions, in which order it counts, and the state that follows from it | `base` | How long a session counts as working without news |
| [`terminal`](#terminal) | Which pane a session is in, and the jump to it | `base` | The jump to one more terminal |
| [`companion`](#companion) | Who the Buddy is and how far it has come, from the logs alone | `base`, `events` | What earns XP, or one more species |
| [`store`](#store) | The [data directory](#data-directory): its files, its locks and its settings | `base`, `events`, and of `terminal` only the type `Pane` | One more file in the data directory |
| [`sync`](#sync) | The exchange of the logs with other devices | `base`, `events`, `store` | One more transport |
| [`skills`](#skills) | The skill that comes with Buddy, the recipes, and their commands | `base`, `store` | One more format of test output |
| [`appearance`](#appearance) | How the Buddy itself looks on this device: the look that was chosen, a pet of your own, the art of the species, and a nap | `base`, `events`, `companion`, `store` | How a species is drawn, or what a sprite sheet may hold |
| [`agent`](#agent) | One adapter for each agent program, the hook, `buddy connect`, and what the agents have used | `base`, `events`, `terminal`, `store`, `sync` | One more agent program |
| [`view`](#view) | What a command shows of the sessions, and the way to one: the live view, the beach with all that is on it around the Buddy, the stream, and one line | All of the above | One more thing on the beach, one more key in `buddy watch`, or one more message in the stream |
| [`main`, `hatch`, `status`, `level`](#beside-the-groups) | The start of the program, and the commands that read from several groups | Every group | One more line in `buddy status` |

- **Groups use each other in one direction only**, that of the table. What a group may not use, it is given from outside, as a value or a function.
- **No group uses `view`.** The files beside the groups may, and today only `main` does.
- **Only `main` uses the files beside the groups**, except that `status` uses `hatch`.
- **The file of a group is its front.** Keep private there what only the group needs.
- **A command belongs to the group that it is about**, such as `buddy look` to `appearance`. Only one that reads from several groups stands beside them. What decides is what a command is about, and not how often it reads the logs: one that shows the sessions or takes the user to one is in `view`, as `buddy line` and `buddy open` are, and one about the Buddy that needs several groups is beside them, as `buddy level` is.

[`tests/architecture.rs`](../tests/architecture.rs) reads the code and fails if a group uses one that it may not, if modules use each other in a circle, or if a module has no group. It knows no exceptions. A group that needs another one against the table needs a change of [decision 036](decisions/036-modules-by-what-they-are-for.md), which also says why it is so. The groups came with a [refactoring](refactoring.md), after a [review](architecture-review.md).

## The modules

Every module but those of tests stands here once, with its path below `src/`. The first row of each group is its front. A smaller part of a module is named in the row of that module. **The layer** says what kind of code it is. No test checks it. A front without code of its own has none.

| Layer | What it means |
| --- | --- |
| domain | Rules, without files or other programs. The time comes from outside. |
| application | What a command does, step by step |
| infrastructure | Files, other programs and the system |
| presentation | What the user or another program sees or calls |

### `base`

These modules hold no rule of Buddy and use no other module of the crate.

| Module | Layer | What it does |
| --- | --- | --- |
| `base` | – | Only lists its parts, which all the crate may use. |
| `base::names` | domain | What a name of a device or a Buddy may be, and what an ID looks like. It also makes the random IDs that callers pass into the domain. |
| `base::text` | domain | Take out of a text what could control the terminal or change the direction of a line, and say how long ago something was. |
| `base::files` | infrastructure | Read a file that may not be there, replace one as a whole, with or without flushing it and with its permissions, and create files and folders for the user only. Shared by `store`, `sync::git`, `agent::config_file`, `appearance::pets` and `skills::recipes`. |
| `base::program` | infrastructure | Find the command of a terminal: on the `PATH`, else where that terminal keeps it, or the first of several places where package managers put it. Or find the full path of a command on the `PATH`, without the folders in it that are not absolute. Shared by `terminal::rex`, `terminal::cmux`, `terminal::ghostty`, `terminal::tmux`, `skills::recipes` and `agent::ccusage`. |
| `base::background` | infrastructure | Start a hidden command of this binary without waiting, leave the terminal, stop on signals, and tell the parent process. Shared by `sync`, `view::watch`, `view::open`, `view::frames`, `skills::run` and `base::child`. |
| `base::time` | infrastructure | The clock, in milliseconds since the Unix epoch, how long a minute and a day are, and when something is due that is done again and again. |
| `base::stdio` | infrastructure | Print what a command says, also when the reader left early, ask a question if there is a terminal, without counting what was typed before it, and tell whether the other end is closed. |
| `base::child` | infrastructure | How a command ended, and how to end it with all it started. Runs one with a time limit, with stdout and stderr in a pipe each, or with both in one pipe and without a terminal. For the second, this binary starts itself, leaves the terminal and becomes the program. Shared by `sync::git`, `skills::run` and `agent::ccusage`. |

### `events`

Everything here is deterministic.

| Module | Layer | What it does |
| --- | --- | --- |
| `events` | domain | Event types, the order in which every fold reads the logs, the fold of the state, what to open next and every time limit. Time and IDs come from outside. Its part `line_fields` reads the fields that an event can have from a line, and [holds nothing of the others](domain-model.md#large-lines). Its part `notes` says with which bottles [a note of a session](notes.md#a-note-that-comes-back) shows and when it ends, from the logs, the notes and the time. Its part `tokens` has [the rules by which the tokens of each day add up](tokens.md#how-it-adds-up), for whoever reads the logs and for the command that decides whether to record a day again. Its part `sessions` lists the sessions of an agent on a device that wait, work, have finished or are idle, and says what each does. Its part `folders` says [which folder of the user a session is in](notes.md#which-session-is-in-which-folder), what the folders are called, and how many fit. All that others use is in `src/events.rs`. |

### `terminal`

`pane`, `command` and `processes` use none of the terminals, and only `own`, `jump` and `raise` choose between them.

| Module | Layer | What it does |
| --- | --- | --- |
| `terminal` | – | Lists its parts and passes on what the rest of the crate may name: `Pane`, `VARIABLES`, `own`, `focus`, `Jumper`, `raise` and `output`. Of the parts, only `console` is public, for a hidden command that `main` runs on Windows. |
| `terminal::pane` | infrastructure | What a pane is, as it is recorded: recognize one from a set of variables, and check the shape of each field. |
| `terminal::command` | infrastructure | Run a command of a terminal or of the system with a deadline, and read what it prints. |
| `terminal::processes` | infrastructure | Only on macOS: the table of processes that `ps` prints, one process in it, and all those above one. Shared by `terminal::app` and `terminal::tab`. |
| `terminal::own` | infrastructure | Find the pane that a hook runs in: by its variables, else with `terminal::ghostty`, `terminal::console` or `terminal::app`. |
| `terminal::jump` | infrastructure | Have the terminal of a pane focus it, by what each terminal offers. For `view::watch`, it does so in the background, and a new jump ends the one before. |
| `terminal::tmux` | infrastructure | The one command of tmux that Buddy runs, for the jump. |
| `terminal::raise` | infrastructure | Bring the app of a pane to the front on macOS, for `buddy open --raise`: which app it is, whether it runs, and the system's `open`. |
| `terminal::app` | infrastructure | Only on macOS: find the app that a session runs in, among the processes above the hook, for a terminal whose pane no variable names. It asks `terminal::tab` for the tab in Terminal and iTerm2. |
| `terminal::tab` | infrastructure | Only on macOS: tell which tab of Terminal or session of iTerm2 a process runs in, and select it. |
| `terminal::rex` | infrastructure | Every command of Rex that Buddy runs, and what its answers mean, for the jump. |
| `terminal::cmux` | infrastructure | The same for cmux. |
| `terminal::ghostty` | infrastructure | Only on Linux: tell which surface of Ghostty a process runs in, and bring it to the front with the help of the session bus and Hyprland. |
| `terminal::console` | infrastructure | Only on Windows: tell which console window or window of Windows Terminal a process runs in, find its tab, and bring it to the front. |

### `companion`

Nothing here reads a file or draws.

| Module | Layer | What it does |
| --- | --- | --- |
| `companion` | domain | Lists its parts, which are all public. Its own code is the type `Facts`, what the logs say about the Buddy that matters for its look: its species, and its level with the forms it has evolved to. |
| `companion::form` | domain | The [forms and the milestones](evolution.md#the-forms), with their names and levels: which form a level has, which milestone comes next, and which was crossed. Also which of the three looks of a species a form has, and [how strong the effects of each form are, and in which colors](evolution.md#the-effects). |
| `companion::evolution` | domain | [Which form a Buddy has](evolution.md#ready-and-evolved), from its level and its events, and which evolutions are ready. The one place with this rule. Also tells a running view when the user evolved the Buddy on this device. |
| `companion::progression` | domain | Count what earns [XP](progression.md) in the logs and what does not, turn it into a level, and tell a running view when that rose and which milestone it crossed. Every number of the rule set is here. |
| `companion::journal` | domain | Count the finished turns of today and of the seven days before, and turn them into a [castle and shells](domain-model.md#the-journal). Where a day starts comes from outside. |
| `companion::identity` | domain | Find the [Buddy](decisions/011-identity-from-the-event-logs.md) in the logs, and check every value of a hatch. The name of a Buddy that was given none is here. |
| `companion::species` | domain | The species there are, their order, and what each is called on the command line and in the logs. The comments of the enum are texts of the help. |

### `store`

Of `terminal`, it needs only `Pane`, to keep the pane of each session.

| Module | Layer | What it does |
| --- | --- | --- |
| `store` | infrastructure | Data directory, device ID, names of the device and of sessions, sync setup, request and record, the switch of the desktop pet, files of a pet, and locks. Its part `log` writes and replaces the log files, `reader` follows them and tells the gaps, `panes` holds the pane record, and `notes` adds to [the file of the notes](notes.md#the-file), keeps which one that is, and keeps the notes of sessions. `folders` keeps [the folders that a note can be for](notes.md#folders-that-a-note-can-be-for) and the one in which each session was started. Of these, it passes on `Reader`, `Gap`, `tell_gaps`, `KnownPane`, `NotesChoice` and `parse_file_name`. |

### `sync`

What leaves this device and what is taken in is decided in `sync`, once for every transport.

| Module | Layer | What it does |
| --- | --- | --- |
| `sync` | application | The [exchange](sync.md#the-contract-of-a-transport) that every transport shares, the commands of `buddy sync`, and [when it runs by itself](sync.md#syncing-by-itself). Its part `settle` holds [`restore` and `keep`](sync.md#before-something-is-replaced), and gets the question from outside, and `merge` puts a log together for `restore`. Its part `setup` [finds or makes the repository](sync.md#set-it-up-with-github). `lines` says what may leave and enter, `difference` how two logs differ, `checksum` tells that [between two syncs](sync.md#between-two-syncs), and `reason` puts into words why a log is not sent. `record` keeps how the syncs went, and `schedule` decides when one is due. Hooks and views ask for a sync there. Of its parts, `witness` is public. Of the others, it passes on `HeldBack`, `Kind`, `held_back`, `BACKGROUND`, `Receiving`, `background`, `request`, `Consent`, `keep`, `restore` and `set_up`. |
| `sync::transport` | infrastructure | The trait of a [transport](sync.md#the-contract-of-a-transport), why it may refuse a log, and the largest log. |
| `sync::git` | infrastructure | The [git transport](sync.md#the-git-transport). Run `git` with deadlines in a repository of its own. |
| `sync::github` | infrastructure | The user's account on GitHub, asked through `gh`: who is signed in, whether a repository is there, private and one of Buddy's, and make one. |
| `sync::witness` | application | The record of [logs that were rewritten](progression.md#another-device-as-a-witness), and what `buddy status` says about it. `sync` compares the logs and adds to it. |

### `skills`

These modules are the [skill that comes with Buddy and the recipes](skills.md), with their commands.

| Module | Layer | What it does |
| --- | --- | --- |
| `skills` | – | Only lists its parts. `recipe`, `recipes` and `run` are public. |
| `skills::test_failures` | domain | The [skill `test-failures`](skills.md#first-skill--test-failures): turn the output of `cargo test` or `pytest` into a report, as text or as one JSON object. A pure function of that output, with all of its limits. `skills::test_failures::cargo` and `skills::test_failures::pytest` each read one format, and their `gates` prove on their own that a run passed. Its part `answer` writes the report as text, within a size that arrives whole, and `parts` takes apart what a test said before it failed. For cargo, `errors`, `lines` and `panics` read what rustc, libtest and Rust write, and for pytest, `failures` and `coverage` what pytest and pytest-cov do. |
| `skills::recipe` | domain | The definition of a [recipe](skills.md#recipes-in-the-terminal), what an approval holds and when it fits, how an argument is shown, and whether the reducer and the exit code agree. |
| `skills::repository` | infrastructure | Which git repository a folder belongs to, and whether that lists it. Reads files and starts nothing. |
| `skills::recipes` | application | The commands `buddy skills`, `buddy learn` and `buddy forget`, and all that has to be checked before a recipe runs. |
| `skills::run` | application | The command `buddy run`: read the input up to its limit, or start a recipe that was approved, and hand the output to a skill. |

### `appearance`

Beside `base`, `events` and `companion`, these modules use the data directory, and no view.

| Module | Layer | What it does |
| --- | --- | --- |
| `appearance` | – | Only lists its parts, which are all public. |
| `appearance::mood` | domain | What the pet does while the sessions are in a state, and which row of a sheet and which pace go with it. |
| `appearance::sheet` | domain | The [format of a pet of your own](agent-integration.md#your-own-pet): what its ID may be, which files it has, which sheet a form has, and how a sprite sheet is cut into pictures. `highest` is the one place that says which form's sheet goes with the form that is drawn. Files come from outside. |
| `appearance::fields` | domain | A small JSON object, such as `form.json` or `pet.json`, whose fields that Buddy does not know stay as they are written. |
| `appearance::pet` | domain | The pictures of a pet, and which one to show for a mood and a time. |
| `appearance::alpha` | domain | How opaque a pixel of a pet has to be to count. |
| `appearance::hue` | domain | The [color of the effects](evolution.md#the-color-of-its-effects) around a pet of your own, from its picture at rest. A color that its `pet.json` names comes first, in `appearance::pet`. |
| `appearance::choice` | application | Decide [which pet is drawn](agent-integration.md#your-own-pet), for `view::watch`, `view::frames` and `status`, also while a view is open. `Choice::drawn` is the one place that says whether that is a pet of your own or which species. Also the words in which commands say what is drawn. |
| `appearance::form` | application | [Which form](evolution.md#choose-a-form) this device draws, and whether with [effects](evolution.md#the-effects), as `form.json` says, also while a view is open. `Shown::drawn` is the one place that says which form that is. |
| `appearance::look` | application | The command `buddy look`, which sets the [look of this device](agent-integration.md#one-look-for-every-view), chooses a form and turns the effects off and on. |
| `appearance::pets` | application | The command `buddy pet add`, which copies [a pet of your own](agent-integration.md#add-a-pet) into the data directory and has `look` show it. |
| `appearance::art` | presentation | How each species is drawn in each art form: its pixels, its colors, and how it leans, breathes and waves. The evolved looks are in the module itself, and the infant and ascended ones in its two parts. |
| `appearance::nap` | presentation | The "z"s of a nap, their pace and their place at the head of a pet, for the beach and for pictures. |
| `appearance::sprite` | presentation | Scale the pictures of a pet of your own to the room it has on the beach, or make images of the same size of them. |

### `agent`

The adapters are one file for each agent program, directly in `src/agent/`, where a test of the npm package reads them. The other modules work through them.

| Module | Layer | What it does |
| --- | --- | --- |
| `agent` | infrastructure | [What is particular to one agent program](decisions/022-one-file-per-agent.md), each in a file of its own: what its payloads mean, how the pane of a session is found, its settings file, the entries, and what to tell the user before and after a change. `agent::codex::pane` tells whether Codex has a terminal of its own, and else [finds its pane](agent-integration.md#the-pane-of-a-codex-session) among the processes of this device. `agent::hermes::seat` finds [the folder and the pane of a session](agent-integration.md#the-pane-of-a-hermes-session) by what Hermes notes about each terminal. The file itself holds the enum `Agent` and the types in which the adapters speak: `Adapter`, `Report`, `PaneOf` and `Settings`. Only `Agent` can be named outside, and the commands in `hook`, `connect`, `usage` and `tokens`. |
| `agent::claude`, `agent::codex`, `agent::copilot`, `agent::qwen`, `agent::codebuddy`, `agent::workbuddy`, `agent::qwenwork`, `agent::hermes` | infrastructure | The adapters: Claude Code, Codex, GitHub Copilot CLI, Qwen Code, CodeBuddy Code, WorkBuddy, QwenWork and Hermes Agent. |
| `agent::processes` | infrastructure | A look at the processes of this device, for an agent that runs its hooks in the background: the list, and the folder, the arguments and single variables of one of them, within a time limit. |
| `agent::config_file` | infrastructure | A settings file of another program. Follow links to it, keep a backup and replace it as a whole. |
| `agent::document` | infrastructure | The text of a settings file as the object whose hooks change, and back: which of the two formats it has, and what else changes in the text. |
| `agent::json` | infrastructure | Parse JSON that will be written again, and refuse repeated keys, which would get lost. |
| `agent::yaml` | infrastructure | Take the hooks out of a YAML file, and replace [only their lines](integration-reference.md#a-settings-file-in-yaml). |
| `agent::usage` | application | The command `buddy usage`: note the [limits of Claude Code](agent-integration.md#the-limits-of-claude-code) that its status line gets, and say them in one line. |
| `agent::tokens` | application | The command `buddy tokens`: add up [what the agents have used](tokens.md) by agent, model and time, and say it as a table or as one JSON object. Its part `stored` turns the [storing of days](tokens.md#a-lifetime-of-tokens) on and off, finds out which days are due, and writes them. |
| `agent::ccusage` | infrastructure | [Find and run ccusage](tokens.md#how-ccusage-is-found-and-run), and check that its answer adds up. |
| `agent::connect` | application | The commands `buddy connect` and `buddy disconnect`: preview, question and result. |
| `agent::entries` | application | Which hooks are Buddy's own, and how to add, update and remove them in parsed settings. The type `Layout` holds all rules that depend on how an agent lays out its hooks. No files and no terminal. |
| `agent::record` | application | What is recorded when an agent reports something: whether it is news, and then that a plan waits, the event, the request for a sync, the name of the session and its pane, in this order. It also holds how long a hook waits for its turn. |
| `agent::hook` | presentation | The command `buddy hook`: read a payload, and hand what an adapter makes of it to `agent::record`. It says what went wrong on stderr only, and always succeeds. |
| `agent::like_claude` | infrastructure | What the hooks of Claude Code pass on, for the adapters of the agents that took its events and fields over. |

### `view`

Only `main` uses this group. `watch` and `frames` run until they are left. They share `session` and not a loop, because each has a pace, a way to end and things to do of its own. `line` and `open` read the logs once.

| Module | Layer | What it does |
| --- | --- | --- |
| `view` | – | Only lists its parts. The commands are public: `watch`, `frames`, `open`, `line`, `note` and `desktop`. |
| `view::animation` | domain | The time that moves what `view::watch` and `view::frames` draw. It starts over after a day, so that it stays fine enough. What lasts for a moment is measured by the view itself, in a time that never starts over. |
| `view::clock` | domain | A time of day, and one with its date. Which one it is now comes from outside. |
| `view::local_time` | infrastructure | The time of day, the date and when the last days started, in [the time zone of this device](decisions/012-local-time.md). |
| `view::open` | application | Open the next bottle and find its pane, or open all finished ones, shared by `buddy watch` and `buddy open`. Also the JSON answer of `buddy open`. |
| `view::line` | application | The command `buddy line`: the counts of the state in [one line](agent-integration.md#one-line-for-a-status-line). |
| `view::note` | application | The commands `buddy note` and `buddy notes`: [add a note to a Markdown file](notes.md), keep it for its session or end those of one, say or choose which file it is, and [list the sessions](notes.md#list-the-sessions) to take one for. Its part `folders` [adds a folder to that list and removes one](notes.md#folders-that-a-note-can-be-for). Its part `entry` holds the form of an entry, a pure function of the text, the time and the end of the file. Its part `sessions` holds the answer with that list. |
| `view::desktop` | application | The commands of `buddy desktop`, [the switch of the desktop pet](integration-reference.md#the-switch-of-the-desktop-pet). |
| `view::session` | application | What `view::watch` and `view::frames` both know of the logs: the state, the level, the Buddy and the gaps. In one step it takes over a new [look](agent-integration.md#one-look-for-every-view), and in one of its own whether there are effects. In another it starts a sync if one is due, looks at the logs, folds them again if they changed, and tells whether the level rose. What a gap held back until then is no news. In the last, which only the stream uses, it reads the [notes of the sessions](notes.md#in-the-stream) and works out which have ended if they or the logs changed. Also the rule that leaves out the finished bottle of the session that calls, which `view::open` uses too. |
| `view::watch` | presentation | Terminal loop, keys and the plain text fallback. Its part `guard` restores the terminal when the loop cannot, `gallery` shows the pet as an image, and `places` keeps bottles and boats where they are. |
| `view::frames` | presentation | The pet and the state as a stream for the mod and the desktop pet. Clock and process end stay here. Its part `message` holds the form of each message, and `figure` what moves and what the reader has of it. It sends the form with its effects and what is ready, and says when an evolution has a burst. `again` is no stream: it gives the two looks of [an evolution that is played again](evolution.md#play-it-again). |
| `view::beach` | presentation | Draw the scene. Rendering is a pure function of area, time, art or picture, and scene state, which includes the time of day and the journal. The pet without the beach is one of time, art and pose. Each thing on the beach is a part of `view::beach` that knows its place and its pixels: `scenery`, `finds`, `boats`, `bottles`, `buddy`, `effects` and `writing`. `effects` knows only a silhouette, the time, and the numbers and colors of the form. |
| `view::daylight` | presentation | The colors of the beach, the sun and the moon for a [time of day](#time-of-day). |
| `view::images` | presentation | [Images over a view](decisions/030-images-in-the-live-view.md): ask whether the terminal can show them, tell its answer from keys, send each picture once and place it. It returns what to write. |
| `view::images::kitty` | infrastructure | The commands of the graphics protocol of kitty, and what its answers mean. |

### Beside the groups

They may use every group.

| Module | Layer | What it does |
| --- | --- | --- |
| `main` | presentation | Parse commands with clap. |
| `hatch` | application | The commands `buddy hatch`, `buddy rename` and `buddy species`. What can change about a hatched Buddy implements the trait `Change`. Its part `evolve` is the command `buddy evolve`. |
| `status` | application | The command `buddy status`, as text or as [one JSON object](domain-model.md#the-buddy). It takes from `hatch` what both say about a Buddy. |
| `level` | application | The command `buddy level`, as text or as one JSON object. |

### Outside the package

| Part | Layer | What it does |
| --- | --- | --- |
| `claude-mod/` | presentation | TypeScript. Keep `buddy frames` running, turn pixels into cells or an image, lay out text and run `buddy open` and `buddy note` when asked. No art, animation or session rules. |
| `desktop/` | presentation | Rust, with a page in JavaScript. The pet on the desktop, a workspace of its own. It draws what `buddy frames` sends, and around it effects with the numbers and colors that come with it, and runs commands of `buddy`. [Its page](../desktop/README.md#where-a-change-belongs) describes its core and the layers of its app. |

They share no code with the CLI. [Recorded lines](../tests/contract/README.md) of the real binary hold the three together.

### Traits

Introduce a trait where substitution or testing needs one. There are three, `Transport` in `sync::transport`, `Change` in `hatch` and `Protocol` in `view::images`.

## Data directory

`BUDDY_HOME` if set. Otherwise `~/Library/Application Support/buddy` on macOS, `%LOCALAPPDATA%\buddy` on Windows, and `$XDG_DATA_HOME/buddy` or `~/.local/share/buddy` elsewhere. If neither these variables nor the system name a folder, [every command that needs it fails](domain-model.md#without-a-place-for-the-data).

It may be a link, and so may `events/`. If such a link leads nowhere, for example to a disk that is not connected, that is [a gap](domain-model.md#what-cannot-be-read) and not an empty history, and nothing is created in the place it leads to.

| Path | Content | Leaves the device |
| --- | --- | --- |
| `copy-before-keep-1.jsonl` and so on | What the repository held of this device's log before a [`buddy sync keep`](sync.md#keep-the-log-of-this-device). It may hold lines that somebody forged, and Buddy never reads it as a log. | Never |
| `ccusage/ccusage.json` | Empty settings for [ccusage](tokens.md#how-ccusage-is-found-and-run), which runs in this folder. There after the first `buddy tokens`, and written again if it says anything else. | Never |
| `device-id` | Random ID, created when it is first needed | Never |
| `device-name` | The name set with `buddy device-name`. If it is missing or invalid, the name is `device-` and the first four characters of the device ID. | Only the name, as the [label](sync.md#labels) of events |
| `desktop-off` | Empty, there while the [desktop pet](integration-reference.md#the-switch-of-the-desktop-pet) is off | Never |
| `events/<device-id>.jsonl` | One [event](domain-model.md#events) per line. This device appends only to its own. The others are [copies that arrived](sync.md#the-contract-of-a-transport), replaced as a whole. | A copy of its own, if sync is set up |
| `form.json` | Which form [`buddy look --form`](evolution.md#choose-a-form) chose, and that `--effects off` turned the effects off. Missing if neither did, unless it holds another field, such as one from a later version. | Never |
| `form.lock` | Empty, held while `buddy look` replaces `form.json` | Never |
| `hatch.lock` | Empty, held while a Buddy hatches, is renamed, changes its species or evolves | Never |
| `log.lock` | Empty, held while an event is added to this device's log, and for a moment while [`buddy sync restore` replaces it](decisions/014-a-sent-log-only-grows.md#events-that-come-meanwhile) | Never |
| `log-before-restore.jsonl` | This device's log as it was before the last [`buddy sync restore`](sync.md#a-log-that-lost-something) | Never |
| `look.json` | What [`buddy look`](agent-integration.md#one-look-for-every-view) chose: the ID of a pet, a species, or the hatched one, and when. Missing if nothing is chosen. | Never |
| `notes.json` | The folder and the name of the file that [`buddy notes`](notes.md#choose-the-folder) chose. Missing if neither is chosen. If it cannot be read, nothing is noted until it is replaced. | Never |
| `note-folders.json` | The [folders that a note can be for](notes.md#folders-that-a-note-can-be-for), as full paths, at most 20. Missing if none was ever added. If it cannot be read, it is not replaced. | Never |
| `note-folders.lock` | Empty, held while `buddy notes` replaces `note-folders.json` | Never |
| `notes/` | The [notes](notes.md#the-file), if no folder is chosen for them, in `Buddy.md` or the file that was chosen. Buddy only adds to it. | Never |
| `panes.json` | The [terminal pane](agent-integration.md#jump-to-the-pane) of each of the 200 sessions with the latest events, and whether it was inferred. For Terminal and iTerm2, also the IDs of two processes and when one of them was started. On macOS, the bundle ID and the name of the app for a session without a known pane. While a hook looks for the pane of a Codex or Hermes session, the ID of that search. | Never |
| `panes.lock` | Empty, held while a hook replaces `panes.json` | Never |
| `pets.lock` | Empty, held while `buddy pet add` writes the files of a pet | Never |
| `recipes.json` | The [recipes you have learned](skills.md#what-an-approval-is): for each the path of the repository, the whole definition, and the path of the program. If it cannot be read, no recipe runs and it is not replaced. | Never |
| `recipes.lock` | Empty, held while `recipes.json` is replaced | Never |
| `rewritten-logs.json` | Which [logs of other devices were rewritten](sync.md#a-log-that-was-rewritten): for each finding the ID and name of the device, the time and four counts. At most 20 of one device and 200 in all. If it [cannot be read](progression.md#what-is-stored-in-addition), it is not replaced. | Never |
| `session-folders.json` | The [folder in which each session of Claude Code was started](integration-reference.md#the-folder-of-a-session), as a full path, for the 200 that were written down last: the agent, the ID of the session, and the folder | Never |
| `session-folders.lock` | Empty, held while a hook replaces `session-folders.json` | Never |
| `session-names.json` | The [names of the sessions](integration-reference.md#the-name-of-a-session) that have one, of the 200 with the latest prompts: the agent, the ID of the session, and the name. Missing if no session ever had one. | Never |
| `session-names.lock` | Empty, held while a hook replaces `session-names.json` | Never |
| `session-notes.json` | The [notes that come back](notes.md#files), at most 5 for a session and 200 in all: the agent, the ID of the session, the time and the first line. Missing if none was ever taken for a session. Only `buddy note` writes it. | Never |
| `session-notes.lock` | Empty, held while `buddy note` replaces `session-notes.json` | Never |
| `sync.json` | The transport and its address, which can hold a token. | Never |
| `sync/git/` | A bare repository for the [git transport](sync.md#the-git-transport). It can be fetched again. | Only this device's branch, and [a default branch](sync.md#the-default-branch) without any log if the repository is empty |
| `sync.lock` | Empty, held during a sync | Never |
| `sync.wanted` | Empty, there while something recorded here waits to be sent | Never |
| `sync-background.lock` | Empty, held by the one process that syncs in the background | Never |
| `sync-status.json` | When the last sync was tried and when it last worked, how many failed since, the last reason, and how many events and lines of this device the other side was last seen to hold, with [checksums](sync.md#between-two-syncs) of what they say. Also a [mark of that copy](sync.md#a-copy-that-is-not-what-this-device-sent), for git the ID of the commit, and of one that may be on its way, and whether that one was to [replace what was there](sync.md#keep-the-log-of-this-device). If the log is held back, how many events differ, whose copy it is and a checksum of the log. The ID of the device that all this is about: if `device-id` holds another one, it does not count. The same goes for the address, of which it holds only a checksum without the login. | Never |
| `tokens.json` | There while [`buddy tokens on`](tokens.md#a-lifetime-of-tokens) holds, with the version of ccusage with which all stored days were last compared. The days themselves are events. | Never |
| `tokens.lock` | Empty, held while [`buddy tokens`](tokens.md#a-lifetime-of-tokens) stores a day or turns storing on or off | Never |
| `usage.json` | The [limits of Claude Code](agent-integration.md#the-limits-of-claude-code) as each of the 20 latest sessions told them last: the ID of the session, when, and for each limit how much is used and when it resets. Only with `buddy usage --tee` in the status line. A run that Claude Code ends at the wrong moment can leave a draft beside it, `usage.json.` and an ID, which can be deleted. | Never |
| `waiting-plans.json` | The IDs of the last 200 events that say that [a plan of Copilot CLI waits](integration-reference.md#copilot-cli-hook). Missing if none ever did. | Never |
| `waiting-plans.lock` | Empty, held while a hook replaces `waiting-plans.json` | Never |
| `pets/<id>/` | A [pet of your own](agent-integration.md#your-own-pet), `pet.json`, its sprite sheet and those [for its forms](evolution.md#a-sheet-for-a-form). Only [`buddy pet add`](agent-integration.md#add-a-pet) writes here. If it is killed at the wrong moment, it can leave a draft of a file, with its name and an ID, which can be deleted. | Never |

**Everything here is for the user only.** On Unix, Buddy creates folders with mode 0700 and files with 0600, also locks, drafts and the backup.

- Files and folders of earlier versions could be read by every user of the machine. The next time Buddy writes to such a file, or to a log in `events/`, it takes the permissions of the others away. It never gives any. If that fails, it writes all the same.
- At the usual place, the data directory itself is closed in the same way by the next event, and with it everything inside, also what is never written again. If `BUDDY_HOME` names a folder that exists, its permissions stay, because it may have other uses. So do those of a folder that the data directory or `events/` only links to.
- Whoever gave others access on purpose loses it. Buddy cannot tell that from what an earlier version did.
- Git creates the files in `sync/git/` by its own rules. The folder around them keeps others out.
- `pets/` and `notes/` are yours, so Buddy leaves the permissions of what is there alone. What `buddy pet add` and `buddy note` create is for you only.
- On Windows, Buddy sets nothing. `%LOCALAPPDATA%` belongs to one user already. A folder elsewhere that `BUDDY_HOME` names has the access rules of the folder above it.

Hooks, views, the mod and the sync all run `buddy` as the same user, so nothing else has to read these files.

An append is a single write to a file opened in append mode, so lines from concurrent hooks stay whole. If an earlier write was cut off, the next one starts on a new line. [Decision 004](decisions/004-event-logs.md) records the merge rules.

`panes.json` is replaced as a whole, so readers never see a part. A damaged file counts as empty. The same goes for `session-folders.json`, `session-names.json`, `session-notes.json` and `waiting-plans.json`. But a `session-notes.json` that is too long or no plain file [is never replaced](notes.md#files). Hooks never touch `rewritten-logs.json`, of which only [the damaged entries](progression.md#what-is-stored-in-addition) are left out.

**Only the logs and copies of them are read whole, however large they are.** Every other file here has a limit, so one that has grown or is something else altogether costs no command much memory. For what Buddy writes by itself, which is `ccusage/ccusage.json`, `device-id`, `panes.json`, `rewritten-logs.json`, `session-folders.json`, `session-names.json`, `sync.json`, `sync-status.json`, `tokens.json`, `usage.json` and `waiting-plans.json`, it is 2 MiB, more than any of them can need. A longer one counts as damaged. For what you chose or wrote, the limit follows from what the file can hold. If `form.json`, `look.json`, `note-folders.json`, `notes.json`, `recipes.json` or `session-notes.json` is longer, a command that needs it says so and does not replace it by itself. A longer `device-name` holds no name.

A hook writes its event first and then the pane, so nothing about the pane delays the event or costs it. Only that a plan waits is noted before the event, so that the hook of a tool that ends at the same moment knows it. If that fails, the event is written all the same.

- `panes.lock` covers reading `panes.json`, a look at what this device's log has gained since the hook wrote its event, and replacing the file if the pane is another one. That takes a few milliseconds, and some ten on a slow machine. A hook whose pane is on record already takes the lock too, because an older hook may be about to replace the file. Hooks that run at once queue up for it.
- **A hook waits for its turn for at most a second**, and at most 0.2 seconds before that for `log.lock`. A Codex hook takes `panes.lock` twice and [searches for a second at most](agent-integration.md#the-pane-of-a-codex-session) in between. At a prompt of Claude Code, a hook may also wait a second for `session-names.lock`, if the name of the session is not the last on record. At any event but the end, it may wait a second for `session-folders.lock`, if the folder of the session is not on record. When Copilot CLI shows a plan, a hook may also wait a second for `waiting-plans.lock`. So waiting ends after 3.2 seconds for Claude Code and Codex, 2.2 for Copilot CLI and 1.2 for the other agents. On a Mac, [the look for the app](integration-reference.md#the-jump) can add one more. All that is below the timeout of five seconds in their entries. The hooks of Codex with a timeout of three seconds only remove a pane, and end after 1.2.
- A hook that gives up says so on stderr. The session then keeps the pane it had on record, if any, until its next event.
- **The latest event of a session decides about its pane.** Under the lock, a hook looks whether the log holds a later one, and then leaves the pane to the hook that wrote that. It reads only what was added since its own event. If that holds anything of the session, it reads the whole log once, because a line that is there twice [counts where it came first](decisions/014-a-sent-log-only-grows.md#events-that-come-meanwhile). So a hook that had to wait cannot bring back an older pane. If it cannot tell, for example because the log cannot be read, it records no pane and says so on stderr.

## Windows

Windows is not a supported platform. Buddy compiles there with Rust 1.101 or later, and CI runs the tests that need no Unix terminal, signals or shell scripts.

| Part | State |
| --- | --- |
| Hook, event log, locks, hatch, level | Tested in CI |
| Sync with git | Tested in CI, also that a hook does not wait for it. A command that is given up ends, but not what it started, such as git's helper for https. That needs a job object. |
| [`buddy tokens`](tokens.md) | Tested in CI with a stand-in for ccusage, a script like the one that npm makes. What it started is ended with it. [Tried](tried-live.md#tokens) with the real ccusage on a computer of CI, and the storing of days on Linux only. |
| `buddy connect claude` | Tested in CI through Git Bash. Without Git for Windows, Claude Code uses PowerShell, where the entries fail. That needs entries without a shell. |
| `buddy connect codex` | Refuses. It runs hooks there in another shell, and the entries of Buddy are for a Unix one. By its [source](https://github.com/openai/codex/blob/main/codex-rs/hooks/src/engine/command_runner.rs), that is `cmd.exe`, unless `COMSPEC` names another. Its [page about hooks](https://learn.chatgpt.com/docs/hooks) has `commandWindows` for a command there. |
| `buddy connect copilot` | Refuses. It runs hooks there in another shell, and the entries of Buddy are for a Unix one. By its [reference of hooks](https://docs.github.com/en/copilot/reference/hooks-reference), `bash` is for Unix, and `powershell` has the command for Windows. |
| `buddy connect codebuddy`, `buddy connect workbuddy` | Refuses. Nobody has tried it there. By the [page about hooks](https://www.workbuddy.ai/docs/cli/hooks), CodeBuddy Code runs them only in Git Bash, so the entries may work as they are. |
| `buddy connect qwen`, `buddy connect qwenwork` | Refuses. Nobody has tried it there. The [page of Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) does not say which shell runs a hook there by itself, and that of [QwenWork](https://www.alibabacloud.com/help/en/qwenwork/hooks) says nothing about Windows. |
| `buddy connect hermes` | Refuses. Nobody has tried it there. Hermes runs a hook without a shell, so the entries may work as they are. |
| `buddy frames` | Tested in CI only that it starts and ends with its reader. It does not notice the end of its parent. |
| `buddy watch` | Compiles, never tried in a terminal. Its tests need a Unix one. |
| Time of day and journal | Always noon, and the days of UTC. Windows has no time zone files, so Buddy would have to bring them. |
| Jump | To [Windows Terminal](agent-integration.md#windows-terminal) and to a console window. CI tries it with the real one, and with a stand-in for the agent. |
| The pane of a Codex or Hermes session | None. Nobody looks into other processes there. |
| Recipes | Refused, with a clear error. Ending all that a command started needs a job object. `buddy skills` works. |
| The mod | Never tried |
| [The desktop pet](../desktop/README.md#on-windows) | On trial, and [each release has it](decisions/025-downloads-of-the-desktop-pet.md) with a `buddy.exe`. CI starts it on a desktop of Windows Server and tries its window with a mouse that Windows makes up. |
| Sessions inside WSL | They have a data directory inside WSL, as on Linux, which nothing on the side of Windows reads. |

## The live view

`buddy watch` looks for new events every 250 ms. It reads each file from where it stopped, and from the start if the file shrank or was replaced. It folds all events again only when something changed, for the sessions, the [level](progression.md) and the [journal](domain-model.md#the-journal). It counts the journal again when a new day starts, too.

A new bottle arrives with the next high water, or with a wave of its own if that is more than 4.5 seconds away. Bottles from before the view opened already lie on the sand, also those that [a gap](domain-model.md#what-cannot-be-read) held back until later. At most five are drawn, fewer in narrow panes, and those that [come first](domain-model.md#state) are chosen. A bottle keeps its place in the picture while the others come and go, unless there are more than fit. So the picture does not show the order. The animation starts over once a day, as in the stream, and the bottles that are there then lie on the sand. In a quiet pane only the Buddy, the lone wave and arriving bottles move.

### A pet of your own

It is an image where the terminal can show one, and drawn in half blocks elsewhere, in the same place and size. [Decision 030](decisions/030-images-in-the-live-view.md) tells how the terminal is asked, what it costs and what lies in front of the pet.

### Time of day

The beach has the time of day of the device that shows it, also in quiet panes.

| From | To | The beach |
| --- | --- | --- |
| 20:30 | 5:00 | Night: dark sky, stars, the moon and its light on the water |
| 5:00 | 8:00 | Night turns into dawn, which is complete at 6:30, and dawn into day |
| 8:00 | 17:30 | Day |
| 17:30 | 20:30 | Day turns into dusk, which is complete at 19:00, and dusk into night |

- The hours are the same all year and everywhere. Buddy does not know where it is and does not ask, so they are not those of the real sunrise and sunset.
- The time is looked up [in the zone of the device](decisions/012-local-time.md) once a minute. During a change, the colors move on by one small step each minute, so a quiet pane is drawn no more often than before. If the zone cannot be found, it is always noon.
- Only the scenery changes. Buddy, a pet of your own, bottles and boats keep their colors, and the night is bright enough for a dark pet to stand out.
- The level and the "z"s of a nap are dark or pale, whichever can be read better on what is behind them. The sky behind a letter of the level is drawn without sun, moon or star if those would hide it.
- In quiet panes the stars do not twinkle. The moon is a crescent only where it is large enough.
- `BUDDY_TIME=21:30 buddy watch` shows the beach at another time. Anything that is not a time is ignored. It does not move the days of the [journal](#the-journal).
- `buddy frames` and the mod show the pet without the beach, so they have no time of day.

### Napping

When [nothing is happening](domain-model.md#napping), a species lies down with closed eyes and a small and a larger "z" rise from it. [A pet of your own](agent-integration.md#your-own-pet) holds still and gets the same "z"s. On the full beach a species breathes slowly and the larger "z" comes and goes. In quiet panes everything stands still, and a low one has room for the small one only.

### Boats

Each session that works is a boat out at sea. When it finishes, the boat is gone and its bottle washes ashore. The sessions are those that `buddy frames` counts as `working`, from all devices, under the same [limit for stale work](domain-model.md#state).

- At most five boats are drawn, between the Buddy and the right edge: 5 in a quiet pane of 80 columns, 2 at 40. If more sessions work, `+3` at the right end of the sea tells how many have no boat. Below 31 columns or 7 rows there is no room for either.
- The place of a boat follows from the device, the host and the ID of its session. If another boat lies there already, it takes the next free one. It stays there while others come and go, until the pane becomes too small for it. So after a restart, boats whose places collided can lie in another order.
- Bottles that float by and the Buddy are in front of the boats. The number waits while a bottle is in its place.
- On the full beach they lie at different distances and bob by a pixel. In quiet panes they stand still, just behind the horizon, with the sail against the sky.

### The journal

The sandcastle is the work of today, and the shells are the seven days before, with a starfish for a big day. The [domain model](domain-model.md#the-journal) says what counts and when the castle grows. At local midnight the tide takes it: it is gone, and the day leaves its shell. If the time zone cannot be found, the days are those of UTC.

| Pane | What it shows |
| --- | --- |
| From 80 columns and 24 rows | The castle at the right end of the sand, and the shells in one row to the left of it. Yesterday is beside the castle, the oldest day furthest left. |
| Below 80 columns or 24 rows | Neither. There is no free sand, and small panes stay quiet. |

- Only the size of the pane decides, as for the rest of the beach.
- Both lie below the highest wave and the bottles, and leave out the room for a pet of your own. So nothing covers them and they cover nothing.
- Seven shells are wider than the sand between the Buddy and the castle at 80 columns. There the row goes on beyond the Buddy, with the two oldest days at the left edge. In tall panes it passes in front of its feet.
- Each day has its own place, so a day without work is a gap.
- The castle grows with the Buddy in tall panes, as long as the shells keep their room. They grow only where there is room for that too.
- Castle and shells take on the light of the hour, but less than the sand, so that they can be made out at night. Nothing about them moves.
- `buddy frames` and the mod show the pet without the beach, so they have no journal.

Enter opens the most urgent bottle, appends an opened event and [goes to the session's pane](agent-integration.md#jump-to-the-pane) if this device knows it. The jump runs on its own thread and never holds up the view. The text stays until the next key or for 8 seconds, shortened to fit the pane. With no bottles left, Enter shows a session that still waits again and goes to its pane, without another event. If none waits, it says so and how many sessions are working. `A` opens every finished bottle at once and goes nowhere. Without a terminal, `buddy watch` prints one line per unopened bottle and opens nothing.

SIGINT, SIGTERM and SIGHUP end the view and restore the terminal. When its terminal closes, `buddy watch` exits with success. A second thread, the guard, checks for both every 50 ms and ends the process if the loop is blocked. What belongs to the end of the view is in one place, `leave` in `view::watch::guard`: it takes the images away, restores the terminal, says what the user should know and stops a jump. The loop calls it, or the guard if the loop has not left 400 ms after a signal, and it runs only once. So the loop may wait longer than that for something else, and nothing is missing at the end. It begins with what needs no output, so that a jump and the raw mode end in a frozen terminal too. For the rest, the guard gives the terminal 2 seconds, and then the process ends without it.

## Opening once

`buddy open` reads the logs, opens what Enter would open in `buddy watch`, waits for the jump and writes [one JSON object](integration-reference.md#open-from-a-program). `State::next` in `events` decides what comes next, and `open` in `view::open` records it and finds the pane, for both commands. They differ in what they remember. `buddy watch` knows which text is on screen. `buddy open` is told by its options.

`buddy open --finished` does what `A` does there, and is what the menu of the desktop pet runs. `open_finished` in `view::open` appends the events of all these bottles in one write and asks for one sync.

## The stream

`buddy frames` looks at the event logs every 250 ms like `buddy watch`, and at the pet every 125 ms. It writes a line only when one of them changed. The [format](integration-reference.md#the-stream) is versioned. It looks at the [switch of the desktop pet](integration-reference.md#the-switch-of-the-desktop-pet) every 250 ms too, and goes on while that is off. A [pet of your own](agent-integration.md#your-own-pet) is read once at the start, and each of its pictures is sent once. The command opens no bottles and writes no files. If sync is set up, it starts [background syncs](sync.md#syncing-by-itself), which do write.

When [`buddy look`](agent-integration.md#one-look-for-every-view) chooses while the stream runs, the pet it names is read then, and its pictures are sent. `buddy frames` looks for that as often as at the logs, in a file of a few bytes.

It runs for as long as someone reads. It ends with success when:

- its stdout is closed, which it checks after every pause, also when there is nothing to write,
- its parent process is gone, even if another process still holds the pipe,
- it receives SIGINT, SIGTERM or SIGHUP, even while a write is blocked because the reader stopped reading.

Every round of its loop sleeps before it looks at stdout, so a closed one cannot make it spin.

## Planned — skill execution

Implemented are the first skill and [recipes in the terminal](skills.md#recipes-in-the-terminal), without any record of an execution. How one is recorded is open, because [decision 004](decisions/004-event-logs.md) replaced the database as the source of truth and [decision 010](decisions/010-xp-from-the-event-logs.md) stores no awards.

**The first skill** is a plain command. It reads its input, prints a result and records nothing. It stands apart from the event logs: it neither reads nor writes one, and does not even look for the data directory.

**With learning**, every way leads to one handler: `buddy run`, for a recipe also the slash command and its tool in the mod, and MCP if it is built.

1. The handler resolves the repository and the skill with its source. It refuses a skill that is not learned, or not [confirmed on this device](skills.md#learning).
2. For a [recipe](skills.md#what-a-skill-of-your-own-is), it compares the exact definition and the repository with the approval, and starts the approved program without a shell. Bundled skills start none.
3. It returns a bounded result or a typed failure. Permission rules of the host come before the handler and replace none of these steps.

**With mastery**, each invocation, whatever way it came, also gets a fresh execution ID.

1. Record the activity under its execution ID before starting work. If this fails, stop before execution.
2. On success, record a uniquely keyed completion. It counts once for the mastery of that skill, by its source and ID. A failure, a cancelled run or a denial records none.
3. Report the award only after the record is durable. Retry only transient accounting failures within this process, using the same execution ID and a bounded retry budget. Never repeat the skill during retries. On a permanent error or exhausted budget, return `progression_unconfirmed` (nonzero CLI exit or tool error) explaining that the skill produced a result but the award could not be confirmed. After exit there is no accounting retry. A new invocation starts new work.

The unique execution ID prevents duplicate awards. It cannot guarantee exactly-once execution of an external side effect. The first skill is read-only. A recipe can change anything its command can, so it is never retried by itself. Future mutating tools need their own retry and reconciliation policies.

An MCP process lives for its client connection. No always-on service is required.

## Decisions

- [001 — Rust and terminal interfaces](decisions/001-rust.md)
- [002 — Local-first storage](decisions/002-local-first-storage.md)
- [003 — Deterministic execution](decisions/003-deterministic-runtime.md)
- [004 — Per-device event logs](decisions/004-event-logs.md)
- [005 — The pet inside Claude Code](decisions/005-pet-inside-claude-code.md)
- [006 — Your own pet](decisions/006-your-own-pet.md)
- [007 — Sync transports](decisions/007-sync-transports.md)
- [008 — Who runs sync](decisions/008-who-runs-sync.md)
- [009 — The strip beside sessions, removed](decisions/009-strip-beside-sessions.md)
- [010 — XP from the event logs](decisions/010-xp-from-the-event-logs.md)
- [011 — Identity from the event logs](decisions/011-identity-from-the-event-logs.md)
- [012 — Local time from the time zone files](decisions/012-local-time.md)
- [013 — SHA-1 objects in this repository](decisions/013-sha-1-objects.md)
- [014 — A sent log only grows](decisions/014-a-sent-log-only-grows.md)
- [015 — Releases prepared by release-please](decisions/015-release-please.md)
- [016 — Honest XP](decisions/016-honest-xp.md)
- [017 — Skills from three sources, taught one by one](decisions/017-skills-taught-one-by-one.md)
- [018 — The owner of a log may replace its copy](decisions/018-an-owner-may-replace-the-copy.md)
- [019 — Archives of the program for each release](decisions/019-archives-for-each-release.md), and [029 — Publishing from the release](decisions/029-publishing-from-the-release.md)
- [020 — The pet on the desktop](decisions/020-the-pet-on-the-desktop.md), [033 — It grows with its level](decisions/033-sizes-by-level.md), and [034 — It updates itself on a click](decisions/034-updates-on-a-click.md)
- [021 — One look for all views of a device](decisions/021-one-look-per-device.md)
- [022 — One file for each agent program](decisions/022-one-file-per-agent.md)
- [023 — A mark in the title finds the tab of Windows Terminal](decisions/023-a-mark-in-the-title.md)
- [024 — The limits of Claude Code, from its status line](decisions/024-the-limits-of-claude-code.md)
- [025 — Downloads of the desktop pet](decisions/025-downloads-of-the-desktop-pet.md)
- [026 — An npm package that installs Buddy](decisions/026-npm-package.md)
- [028 — The repository for sync, made through `gh`](decisions/028-a-repository-through-gh.md)
- [030 — Images in the live view](decisions/030-images-in-the-live-view.md)
- [031 — Signing the desktop pet for macOS](decisions/031-signing-the-desktop-pet-for-macos.md)
- [032 — Reminding of a session that waits](decisions/032-reminding-of-a-session-that-waits.md)
- [035 — A Buddy takes another form with its level](decisions/035-forms-by-level.md)
- [036 — Modules by what they are for](decisions/036-modules-by-what-they-are-for.md)
- [037 — Notes that come back with their session](decisions/037-notes-that-come-back.md)
- [038 — An evolution is started by the user](decisions/038-an-evolution-is-started-by-the-user.md) (without playing it again so far)
- [039 — What the programs share](decisions/039-what-the-programs-share.md)
- [040 — A site of the docs, in English and Chinese](decisions/040-a-site-of-the-docs.md)
- [041 — Tokens, counted by ccusage](decisions/041-tokens-from-ccusage.md)
- [042 — A lifetime of tokens](decisions/042-a-lifetime-of-tokens.md)
- [044 — Folders that a note can be for](decisions/044-folders-that-a-note-can-be-for.md)
