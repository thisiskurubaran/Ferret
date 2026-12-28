//! The system Quick Look panel.

use crate::{MacError, Result};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSInteger, NSURL};
use objc2_quick_look_ui::{QLPreviewItem, QLPreviewPanel, QLPreviewPanelDataSource};
use std::cell::RefCell;
use std::path::PathBuf;

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Vec<Retained<NSURL>>>]
    struct Source;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Source {}

    // SAFETY: the signatures match the protocol declaration.
    unsafe impl QLPreviewPanelDataSource for Source {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: Option<&QLPreviewPanel>) -> NSInteger {
            self.ivars().borrow().len() as NSInteger
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(
            &self,
            _panel: Option<&QLPreviewPanel>,
            index: NSInteger,
        ) -> Option<Retained<ProtocolObject<dyn QLPreviewItem>>> {
            let items = self.ivars().borrow();
            usize::try_from(index)
                .ok()
                .and_then(|i| items.get(i))
                .map(|url| ProtocolObject::from_retained(url.clone()))
        }
    }
);

thread_local! {
    /// The panel does not retain its data source, so it is kept here.
    static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

fn panel() -> Result<(Retained<QLPreviewPanel>, MainThreadMarker)> {
    let mtm = MainThreadMarker::new().ok_or(MacError::NotMainThread)?;
    // SAFETY: called on the main thread, as the marker proves.
    unsafe { QLPreviewPanel::sharedPreviewPanel(mtm) }
        .map(|p| (p, mtm))
        .ok_or_else(|| MacError::System("Quick Look is not available.".into()))
}

/// Shows `paths`, or updates the open panel. An empty list closes it.
pub fn show(paths: &[PathBuf]) -> Result<()> {
    let (panel, mtm) = panel()?;
    if paths.is_empty() {
        panel.orderOut(None);
        return Ok(());
    }
    let urls = paths.iter().map(|p| crate::url(p)).collect();
    SOURCE.with_borrow_mut(|slot| {
        let source = slot.get_or_insert_with(|| {
            let this = Source::alloc(mtm).set_ivars(RefCell::default());
            // SAFETY: NSObject's `init` takes no arguments and returns the object.
            unsafe { msg_send![super(this), init] }
        });
        source.ivars().replace(urls);
        // SAFETY: the source implements the protocol and lives as long as the thread.
        unsafe {
            panel.setDataSource(Some(ProtocolObject::from_ref(&**source)));
            panel.reloadData();
            panel.setCurrentPreviewItemIndex(0);
        }
    });
    if !panel.isVisible() {
        panel.makeKeyAndOrderFront(None);
    }
    Ok(())
}

/// True while the panel is open.
pub fn is_open() -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    // SAFETY: called on the main thread, as the marker proves.
    let exists = unsafe { QLPreviewPanel::sharedPreviewPanelExists(mtm) };
    exists && panel().is_ok_and(|(p, _)| p.isVisible())
}
