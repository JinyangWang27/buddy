//! Notifications through `UNUserNotificationCenter`. Tauri's plugin for notifications still uses the deprecated interface
//! before it, and does not tell whether macOS showed anything.

use std::sync::Arc;
use std::time::Instant;

use block2::{DynBlock, RcBlock};
use buddy_desktop_core::remind::Notice;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use tauri::{AppHandle, Manager};

use crate::platform::calls;
use crate::state::Shared;
use crate::threads::on_main;

const REFUSED: &str = "macOS does not let Buddy show notifications. Allow them in System Settings, under Notifications, or choose Never.";

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = AppHandle]
    struct Listener;

    // SAFETY: it adds nothing.
    unsafe impl NSObjectProtocol for Listener {}

    // SAFETY: the signatures are those of the protocol.
    unsafe impl UNUserNotificationCenterDelegate for Listener {
        /// Without it, macOS shows nothing while Buddy is the active app, as after a click on the pet.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            answer: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            answer.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            answer: &DynBlock<dyn Fn()>,
        ) {
            let bottle = response.notification().request().identifier().to_string();
            on_main(self.ivars(), move |app| clicked_notice(app, bottle));
            answer.call(());
        }
    }
);

impl Listener {
    fn new(app: &AppHandle) -> Retained<Self> {
        let this = Self::alloc().set_ivars(app.clone());
        // SAFETY: that is how NSObject is initialized.
        unsafe { msg_send![super(this), init] }
    }
}

/// `None` for a program that is in no bundle, as after `cargo run`. macOS would end it for the question.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Hears of clicks, also of one that started the app. Once, before the app has started.
pub fn listen(app: &AppHandle) {
    if let Some(center) = center() {
        let listener = Listener::new(app);
        center.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
        // The center does not hold it, and it is needed until the end.
        std::mem::forget(listener);
    }
}

/// Whether the app may notify. macOS asks the user only the first time, and answers by itself later.
fn may_notify(then: impl Fn(bool) + Send + 'static) {
    let Some(center) = center() else {
        then(false);
        return;
    };
    let answer = RcBlock::new(move |granted: Bool, _error: *mut NSError| then(granted.as_bool()));
    let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
    center.requestAuthorizationWithOptions_completionHandler(options, &answer);
}

pub fn ask_to_notify(app: &AppHandle, tells: bool) {
    let handle = app.clone();
    may_notify(move |is_allowed| {
        if tells && !is_allowed {
            on_main(&handle, |app| (calls(app).tell)(app, REFUSED));
        }
    });
}

pub fn notify(_app: &AppHandle, notice: &Notice) {
    let notice = notice.clone();
    may_notify(move |is_allowed| {
        if !is_allowed {
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notice.title));
        content.setBody(&NSString::from_str(&notice.body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        // It comes back with a click.
        let name = NSString::from_str(&notice.id);
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&name, &content, None);
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    });
}

/// A click on a notification of macOS, which may open the app a second time for it.
fn clicked_notice(app: &AppHandle, id: String) {
    let shared = app.state::<Arc<Shared>>();
    shared.lock().remind.clicked.note(Instant::now());
    (calls(app).go_to)(app, id);
}
