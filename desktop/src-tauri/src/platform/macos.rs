use tauri::{App, WebviewWindow};

/// No icon in the Dock and no menu bar of its own: the menu is in the menu bar's tray.
pub fn prepare(app: &mut App) -> Result<bool, String> {
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    Ok(false)
}

/// Reading it needs no permission.
pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    Some(objc2_app_kit::NSEvent::pressedMouseButtons() & 1 == 1)
}
