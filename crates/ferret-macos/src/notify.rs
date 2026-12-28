//! Notifications in the corner of the screen.

use crate::{MacError, Result, ns_error};
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::sync::{OnceLock, mpsc};
use std::time::Duration;

type OnClick = Box<dyn Fn(String) + Send + Sync>;
static ON_CLICK: OnceLock<OnClick> = OnceLock::new();

struct Kept(#[allow(dead_code)] Retained<Delegate>);
// SAFETY: the delegate has no state and its methods may be called from any thread.
unsafe impl Send for Kept {}
// SAFETY: as above.
unsafe impl Sync for Kept {}
/// The center does not retain its delegate, so it is kept here.
static DELEGATE: OnceLock<Kept> = OnceLock::new();

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signatures match the protocol declaration.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Shows the notification even when Ferret is in front.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            let id = response.notification().request().identifier().to_string();
            if let Some(f) = ON_CLICK.get() {
                f(id);
            }
            done.call(());
        }
    }
);

/// The center, or an error outside an app bundle, where macOS would end the process.
fn center() -> Result<Retained<UNUserNotificationCenter>> {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return Err(MacError::System(
            "Notifications work only in the installed app.".into(),
        ));
    }
    Ok(UNUserNotificationCenter::currentNotificationCenter())
}

/// Calls `f` with the identifier of a notification the user clicked. Call once at start.
pub fn on_click(f: impl Fn(String) + Send + Sync + 'static) -> Result<()> {
    let center = center()?;
    let _ = ON_CLICK.set(Box::new(f));
    let kept = DELEGATE.get_or_init(|| {
        let this = Delegate::alloc().set_ivars(());
        // SAFETY: NSObject's `init` takes no arguments and returns the object.
        Kept(unsafe { msg_send![super(this), init] })
    });
    center.setDelegate(Some(ProtocolObject::from_ref(&*kept.0)));
    Ok(())
}

/// Asks to show notifications. macOS asks the user the first time and remembers the
/// answer. Blocks until then, so call it from a worker thread.
pub fn request() -> Result<bool> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |allowed: Bool, _: *mut NSError| {
        let _ = tx.send(allowed.as_bool());
    });
    center()?
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &done);
    rx.recv_timeout(Duration::from_secs(120))
        .map_err(|_| MacError::System("macOS did not answer about notifications.".into()))
}

/// Shows a notification. One with the same `id` is replaced.
pub fn show(id: &str, title: &str, body: &str) -> Result<()> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(id),
        &content,
        None,
    );
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |e: *mut NSError| {
        // SAFETY: the system passes a valid error or null, and `retain` accepts both.
        let e = unsafe { Retained::retain(e) };
        let _ = tx.send(e.map_or(Ok(()), |e| Err(ns_error(&e))));
    });
    center()?.addNotificationRequest_withCompletionHandler(&request, Some(&done));
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or(Ok(()))
}
