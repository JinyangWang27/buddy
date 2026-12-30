//! The choices in the menu, and what each of them does. `menu` of the core crate decides which there are.

use std::path::Path;

use buddy_desktop_core::look::Look;
use buddy_desktop_core::menu::Choice;
use buddy_desktop_core::open::{Opener, Outcome};
use buddy_desktop_core::remind::After;
use tauri::AppHandle;

use crate::jump::jump_by_choice;
use crate::page::tell;
use crate::settings::{begin_resizing, change_settings, change_size};
use crate::showing::{hide, opened};
use crate::threads::run_buddy;
use crate::{platform, supervisor};

/// Does what the user chose in the menu.
pub fn choose(app: &AppHandle, choice: Choice) {
    match choice {
        // Whoever chose it at the icon sees no bubble of a hidden pet, so a window says all there is to say.
        Choice::Session(id) => jump_by_choice(app, move |opener, buddy, env| {
            let outcome = opener.open_this(&id, buddy, env)?;
            Ok(Outcome {
                is_there: false,
                ..outcome
            })
        }),
        Choice::OpenFinished => jump_by_choice(app, Opener::open_finished),
        Choice::Look(look) => change_look(app, look),
        Choice::Size(size) => change_size(app, |settings| settings.choose(size)),
        Choice::Resize => begin_resizing(app),
        Choice::Grow => change_size(app, |settings| settings.grow_by_level(!settings.grows)),
        Choice::Hide(minutes) => hide(app, Some(minutes)),
        Choice::Show => opened(app),
        Choice::Remind(minutes) => {
            change_settings(app, |settings| settings.remind_after = After(minutes));
            if minutes > 0 {
                platform::ask_to_notify(app, true);
            }
        }
    }
}

/// Runs `buddy look`. The stream then brings the new pet, as to every view.
fn change_look(app: &AppHandle, look: Look) {
    let run = move |buddy: &Path, env: &[_]| look.choose(buddy, env);
    run_buddy(app, run, |app, chosen| {
        if let Err(why) = chosen {
            tell(app, &why);
        }
        supervisor::ask_status(app);
    });
}
