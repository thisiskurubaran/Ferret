//! Describes photos by their contents, to find near-identical ones.

use crate::convert::{Picture, is_photo};
use crate::{MacError, Result, ns_error};
use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNElementType, VNGenerateImageFeaturePrintRequest, VNImageRequestHandler, VNRequest,
};
use std::path::Path;

/// What a photo shows, as numbers that are close for photos that look alike.
#[derive(Debug, Clone)]
pub struct Print {
    /// Contents.
    pub vector: Vec<f32>,
    /// Colors in a grid of 4 by 4, as red, green and blue.
    pub colors: Vec<u8>,
    /// Pixels.
    pub width: u32,
    /// Pixels.
    pub height: u32,
}

/// Describes one photo with Apple Vision. `None` for files that are not photos.
pub fn print(path: &Path) -> Result<Option<Print>> {
    if !is_photo(path) {
        return Ok(None);
    }
    autoreleasepool(|_| {
        let picture = Picture::open(path)?;
        let small = picture
            .upright(448)
            .ok_or_else(|| MacError::System("The picture cannot be read.".into()))?;
        // SAFETY: plain initializers; an empty options dictionary satisfies any value type.
        let (request, handler) = unsafe {
            (
                VNGenerateImageFeaturePrintRequest::new(),
                VNImageRequestHandler::initWithCGImage_options(
                    VNImageRequestHandler::alloc(),
                    &small,
                    &NSDictionary::new(),
                ),
            )
        };
        let base: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[base]))
            .map_err(|e| ns_error(&e))?;
        // SAFETY: the request has finished and is only used on this thread.
        let found = unsafe { request.results() }.and_then(|r| r.firstObject());
        // SAFETY: as above; the data holds `elementCount` values of `elementType`.
        let vector = found.and_then(|f| unsafe {
            (f.elementType() == VNElementType::Float).then(|| {
                f.data()
                    .to_vec()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_ne_bytes(*b))
                    .collect()
            })
        });
        let colors = crate::convert::colors(&small);
        Ok(vector.zip(colors).map(|(vector, colors)| Print {
            vector,
            colors,
            width: picture.width,
            height: picture.height,
        }))
    })
}
