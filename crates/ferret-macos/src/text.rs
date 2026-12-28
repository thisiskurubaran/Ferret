//! Text from PDFs (PDFKit) and pictures (Vision), on this Mac only.

use ferret_core::index::extract::{TextProvider, truncate};
use ferret_core::{CoreError, Result};
use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::CGRect;
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_pdf_kit::PDFDocument;
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Native text extraction.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacText;

impl TextProvider for MacText {
    fn pdf_text(&self, path: &Path, limit: usize) -> Result<String> {
        autoreleasepool(|_| {
            // SAFETY: the URL is a valid file URL; PDFDocument may be used from any
            // thread as long as one instance stays on one thread, which holds here.
            let doc = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &crate::url(path)) }
                .ok_or_else(|| {
                    CoreError::Invalid(format!("“{}” is not a readable PDF.", path.display()))
                })?;
            let mut out = String::new();
            // SAFETY: `doc` is alive and only used on this thread.
            let pages = unsafe { doc.pageCount() };
            for i in 0..pages {
                // SAFETY: `i` is below the page count.
                let text = unsafe { doc.pageAtIndex(i).and_then(|p| p.string()) };
                if let Some(t) = text {
                    out.push_str(&t.to_string());
                    out.push('\n');
                }
                if out.len() >= limit {
                    truncate(&mut out, limit);
                    break;
                }
            }
            Ok(out)
        })
    }

    fn image_text(&self, path: &Path) -> Result<String> {
        autoreleasepool(|_| {
            // SAFETY: an empty options dictionary satisfies any value type.
            let handler = unsafe {
                VNImageRequestHandler::initWithURL_options(
                    VNImageRequestHandler::alloc(),
                    &crate::url(path),
                    &NSDictionary::new(),
                )
            };
            let mut out = String::new();
            for (line, _) in lines(&handler)? {
                out.push_str(&line);
                out.push('\n');
            }
            Ok(out)
        })
    }
}

/// Recognized lines from top to bottom, each with its place: fractions of the picture's
/// size, counted from the lower left corner.
///
/// The accurate way needs a model that macOS prepares when it is first used. That can fail, for
/// example when the disk is almost full. The simpler way still finds most text then.
/// Preparing takes long, so after such a failure the simpler way is used until the next start.
fn lines(handler: &VNImageRequestHandler) -> Result<Vec<(String, CGRect)>> {
    static SIMPLE: AtomicBool = AtomicBool::new(false);
    let simple = || recognize(handler, VNRequestTextRecognitionLevel::Fast);
    if SIMPLE.load(Ordering::Relaxed) {
        return simple();
    }
    recognize(handler, VNRequestTextRecognitionLevel::Accurate).or_else(|e| {
        // When both fail, the picture is the problem.
        let found = simple()?;
        tracing::warn!(error = %e, "accurate text recognition is not available");
        SIMPLE.store(true, Ordering::Relaxed);
        Ok(found)
    })
}

fn recognize(
    handler: &VNImageRequestHandler,
    level: VNRequestTextRecognitionLevel,
) -> Result<Vec<(String, CGRect)>> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(level);
    request.setAutomaticallyDetectsLanguage(true);
    let base: &VNRequest = &request;
    handler
        .performRequests_error(&NSArray::from_slice(&[base]))
        .map_err(|e| CoreError::Invalid(e.localizedDescription().to_string()))?;
    Ok(request
        .results()
        .iter()
        .flatten()
        .filter_map(|line| {
            let text = line.topCandidates(1).firstObject()?.string().to_string();
            // SAFETY: the request has finished and is only used on this thread.
            Some((text, unsafe { line.boundingBox() }))
        })
        .collect())
}

/// Recognizes the lines of a picture in memory.
pub(crate) fn image_lines(image: &CGImage) -> Result<Vec<(String, CGRect)>> {
    // SAFETY: an empty options dictionary satisfies any value type.
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            image,
            &NSDictionary::new(),
        )
    };
    lines(&handler)
}
