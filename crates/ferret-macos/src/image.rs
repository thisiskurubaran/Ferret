//! Icons and thumbnails as PNG data.

use crate::{MacError, Result};
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

fn png(rep: &NSBitmapImageRep) -> Result<Vec<u8>> {
    // SAFETY: an empty properties dictionary satisfies any value type.
    unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .map(|d| d.to_vec())
    .ok_or_else(|| MacError::System("The picture could not be encoded.".into()))
}

/// Converts any picture macOS can read, such as clipboard TIFF data, to PNG.
pub fn to_png(data: &[u8]) -> Result<Vec<u8>> {
    autoreleasepool(|_| {
        let data = objc2_foundation::NSData::with_bytes(data);
        let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &data)
            .ok_or_else(|| MacError::System("The picture format is not supported.".into()))?;
        png(&rep)
    })
}

/// The Finder icon of an item, `size` pixels wide.
pub fn icon(path: &Path, size: u32) -> Result<Vec<u8>> {
    autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace()
            .iconForFile(&NSString::from_str(&path.to_string_lossy()));
        let side = f64::from(size.clamp(16, 512));
        let mut rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(side, side));
        // SAFETY: `rect` is a valid in-out pointer for the duration of the call; the
        // context and hints are optional.
        let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }
            .ok_or_else(|| MacError::System("The icon could not be drawn.".into()))?;
        png(&NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &cg,
        ))
    })
}

/// A Quick Look thumbnail, at most `size` pixels on each side. Blocks for up to ten
/// seconds, so call it from a worker thread.
pub fn thumbnail(path: &Path, size: u32) -> Result<Vec<u8>> {
    let side = f64::from(size.clamp(16, 1024));
    let (tx, rx) = mpsc::channel();
    autoreleasepool(|_| {
        // SAFETY: all arguments are valid for the call and the initializer has no
        // further requirements.
        let request = unsafe {
            QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                QLThumbnailGenerationRequest::alloc(),
                &crate::url(path),
                CGSize::new(side, side),
                1.0,
                QLThumbnailGenerationRequestRepresentationTypes::Thumbnail,
            )
        };
        let done = block2::RcBlock::new(
            move |rep: *mut QLThumbnailRepresentation, err: *mut NSError| {
                // SAFETY: Quick Look passes either a valid object or null; `retain` accepts both
                // and keeps it alive for this scope.
                let (rep, err) = unsafe { (Retained::retain(rep), Retained::retain(err)) };
                let result = match rep {
                    Some(rep) => {
                        // SAFETY: `rep` is retained above.
                        let cg = unsafe { rep.CGImage() };
                        png(&NSBitmapImageRep::initWithCGImage(
                            NSBitmapImageRep::alloc(),
                            &cg,
                        ))
                    }
                    None => Err(err.map_or_else(
                        || MacError::System("There is no preview.".into()),
                        |e| crate::ns_error(&e),
                    )),
                };
                let _ = tx.send(result);
            },
        );
        // SAFETY: the block only captures a `Sender`, which is safe to use from the
        // background queue it is called on, and Quick Look copies the block.
        unsafe {
            QLThumbnailGenerator::sharedGenerator()
                .generateBestRepresentationForRequest_completionHandler(&request, &done);
        }
    });
    rx.recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| Err(MacError::System("The preview took too long.".into())))
}
