//! What the desktop pet does without a window. The app in `src-tauri` draws, polls the cursor and shows menus; the
//! rules it follows are here, so that they can be tested on any system.
//!
//! The pet is one more reader of `buddy frames`, like the mod in Claude Code. Animation, the state of the sessions
//! and which pet is drawn stay in the CLI. Nothing here reads the event logs.

#[macro_use]
mod listed;

pub mod again;
pub mod aim;
pub mod alpha;
pub mod backoff;
pub mod evolve;
mod file;
pub mod form;
pub mod hide;
pub mod hit;
pub mod icon;
#[cfg(windows)]
mod job;
pub mod kept;
pub mod locate;
pub mod look;
pub mod marks;
pub mod menu;
pub mod note;
pub mod open;
pub mod pixels;
pub mod place;
pub mod process;
pub mod remind;
pub mod resize;
pub mod settings;
pub mod shell;
pub mod shortcut;
pub mod size;
pub mod sizes;
pub mod spot_file;
pub mod start;
pub mod status;
pub mod stream;
pub mod switch;
pub mod text;
pub mod unlock;
pub mod update;
pub mod view;
