//! For a system on which an app can take a key from all others. Neither needs a permission for it.

use std::cell::RefCell;

use buddy_desktop_core::shortcut::Shortcut;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tauri::AppHandle;

use crate::platform::calls;

#[derive(Default)]
struct Keys {
    /// Made for the first key, so that whoever turns none on has nothing of it.
    manager: Option<GlobalHotKeyManager>,
    held: Option<HotKey>,
}

thread_local! {
    /// Only on the main thread, as both systems want it.
    static KEYS: RefCell<Keys> = RefCell::default();
}

pub fn take_key(app: &AppHandle, key: Option<&Shortcut>) -> Result<(), String> {
    let wanted = key
        .map(|key| key.to_string().parse::<HotKey>())
        .transpose()
        .map_err(|e| e.to_string())?;
    KEYS.with_borrow_mut(|keys| {
        if keys.held == wanted {
            return Ok(());
        }
        if let (Some(manager), Some(held)) = (&keys.manager, keys.held.take()) {
            let _ = manager.unregister(held);
        }
        let Some(wanted) = wanted else {
            return Ok(());
        };
        if keys.manager.is_none() {
            keys.manager = Some(GlobalHotKeyManager::new().map_err(|e| e.to_string())?);
            let (app, press_key) = (app.clone(), calls(app).press_key);
            GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                if event.state == HotKeyState::Pressed {
                    press_key(&app);
                }
            }));
        }
        if let Some(manager) = &keys.manager {
            manager.register(wanted).map_err(|e| match e {
                Error::AlreadyRegistered(_) => "another app has it".to_string(),
                e => e.to_string(),
            })?;
        }
        keys.held = Some(wanted);
        Ok(())
    })
}
