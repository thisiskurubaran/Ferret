//! Converting pictures (ImageIO) and PDFs (PDFKit), on this Mac only.

use crate::{MacError, Result};
use ferret_core::files::{FileKind, extension};
use ferret_core::ops::{Conversion, ImageFormat, Pages};
use ferret_core::task::Ctl;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSImage;
use objc2_core_foundation::{
    CFAttributedString, CFBoolean, CFDictionary, CFMutableDictionary, CFNumber, CFRetained,
    CFString, CFType, CFURL, CGAffineTransform, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGInterpolationQuality, CGPDFContextClose, CGPDFContextCreateWithURL,
    CGTextDrawingMode, kCGColorSpaceSRGB,
};
use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName};
use objc2_foundation::{NSCopying, NSString};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality,
    kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
    kCGImageSourceThumbnailMaxPixelSize,
};
use objc2_pdf_kit::{PDFDisplayBox, PDFDocument, PDFPage};
use std::path::{Path, PathBuf};

fn unreadable(path: &Path) -> MacError {
    MacError::System(format!("“{}” cannot be read.", path.display()))
}

fn unwritable() -> MacError {
    MacError::System("The converted file could not be written.".into())
}

/// An opened picture and its size as a person sees it.
pub(crate) struct Picture {
    source: CFRetained<CGImageSource>,
    properties: Option<CFRetained<CFDictionary>>,
    /// Pixels.
    pub width: u32,
    /// Pixels.
    pub height: u32,
    orientation: i32,
}

fn number(d: &CFDictionary, key: &CFString) -> Option<i32> {
    // SAFETY: ImageIO property dictionaries have string keys and Core Foundation values.
    let d = unsafe { d.cast_unchecked::<CFString, CFType>() };
    d.get(key)?.downcast_ref::<CFNumber>()?.as_i32()
}

impl Picture {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let url = CFURL::from_file_path(path).ok_or_else(|| unreadable(path))?;
        // SAFETY: the URL is valid and no options are passed.
        let source =
            unsafe { CGImageSource::with_url(&url, None) }.ok_or_else(|| unreadable(path))?;
        // SAFETY: index 0 is allowed for any source; a missing picture gives `None`.
        let properties = unsafe { source.properties_at_index(0, None) };
        // SAFETY: the keys are constants of ImageIO.
        let (w, h, o) = unsafe {
            (
                kCGImagePropertyPixelWidth,
                kCGImagePropertyPixelHeight,
                kCGImagePropertyOrientation,
            )
        };
        let p = properties.as_deref().ok_or_else(|| unreadable(path))?;
        let size = |key| number(p, key).and_then(|n| u32::try_from(n).ok());
        let (Some(width), Some(height)) = (size(w), size(h)) else {
            return Err(unreadable(path));
        };
        let orientation = number(p, o).unwrap_or(1);
        // Orientations from 5 lie on their side.
        let (width, height) = if orientation >= 5 {
            (height, width)
        } else {
            (width, height)
        };
        Ok(Self {
            source,
            properties,
            width,
            height,
            orientation,
        })
    }

    /// The picture upright, with its longest side at most `max` pixels.
    pub(crate) fn upright(&self, max: u32) -> Option<CFRetained<CGImage>> {
        let longest = self.width.max(self.height);
        if self.orientation == 1 && max >= longest {
            // SAFETY: index 0 was read before and no options are passed.
            return unsafe { self.source.image_at_index(0, None) };
        }
        let side = CFNumber::new_i32(max.min(longest).cast_signed());
        let yes = CFBoolean::new(true);
        // SAFETY: the keys are constants of ImageIO, with the value types it documents.
        unsafe {
            let options = CFDictionary::<CFString, CFType>::from_slices(
                &[
                    kCGImageSourceCreateThumbnailFromImageAlways,
                    kCGImageSourceCreateThumbnailWithTransform,
                    kCGImageSourceThumbnailMaxPixelSize,
                ],
                &[yes.as_ref(), yes.as_ref(), side.as_ref()],
            );
            self.source.thumbnail_at_index(0, Some(options.as_opaque()))
        }
    }
}

/// A white picture to draw on.
fn canvas(width: usize, height: usize) -> Option<CFRetained<CGContext>> {
    // SAFETY: the name is a constant of Core Graphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: a null buffer asks Core Graphics to allocate one of the right size.
    let context = unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            width,
            height,
            8,
            0,
            Some(&space),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
    }?;
    let all = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(width as f64, height as f64),
    );
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(Some(&context), all);
    Some(context)
}

/// Puts a transparent picture on white, because JPEG has no transparency.
fn on_white(image: &CGImage) -> Option<CFRetained<CGImage>> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let context = canvas(w, h)?;
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&context), all, Some(image));
    CGBitmapContextCreateImage(Some(&context))
}

/// The colors of a picture in a grid of 4 by 4, as red, green and blue.
pub(crate) fn colors(image: &CGImage) -> Option<Vec<u8>> {
    const SIDE: usize = 4;
    let mut data = [0u8; SIDE * SIDE * 4];
    // SAFETY: the name is a constant of Core Graphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: the buffer has the size given here and outlives the context.
    let context = unsafe {
        CGBitmapContextCreate(
            data.as_mut_ptr().cast(),
            SIDE,
            SIDE,
            8,
            SIDE * 4,
            Some(&space),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
    }?;
    let side = SIDE as f64;
    let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(side, side));
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&context), all, Some(image));
    drop(context);
    let (dots, _) = data.as_chunks::<4>();
    Some(dots.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect())
}

fn picture(from: &Path, format: ImageFormat, max_side: Option<u32>, out: &Path) -> Result<()> {
    let p = Picture::open(from)?;
    let mut image = p
        .upright(max_side.unwrap_or(u32::MAX))
        .ok_or_else(|| unreadable(from))?;
    let opaque = matches!(
        CGImage::alpha_info(Some(&image)),
        CGImageAlphaInfo::None | CGImageAlphaInfo::NoneSkipFirst | CGImageAlphaInfo::NoneSkipLast
    );
    if format == ImageFormat::Jpeg && !opaque {
        image = on_white(&image).ok_or_else(|| unreadable(from))?;
    }
    let kind = CFString::from_static_str(match format {
        ImageFormat::Jpeg => "public.jpeg",
        ImageFormat::Png => "public.png",
        ImageFormat::Heic => "public.heic",
        ImageFormat::Tiff => "public.tiff",
    });
    let url = CFURL::from_file_path(out).ok_or_else(unwritable)?;
    // The date, camera and place stay; the picture itself is upright now.
    // SAFETY: the copy has the same string keys and Core Foundation values as the
    // original, and the added values have the types ImageIO documents.
    unsafe {
        let properties = CFMutableDictionary::new_copy(None, 0, p.properties.as_deref())
            .ok_or_else(unwritable)?;
        let properties = properties.cast_unchecked::<CFString, CFType>();
        properties.set(kCGImagePropertyOrientation, CFNumber::new_i32(1).as_ref());
        properties.set(
            kCGImageDestinationLossyCompressionQuality,
            CFNumber::new_f64(0.85).as_ref(),
        );
        let to = CGImageDestination::with_url(&url, &kind, 1, None).ok_or_else(unwritable)?;
        to.add_image(&image, Some(properties.as_opaque()));
        if !to.finalize() {
            return Err(unwritable());
        }
    }
    Ok(())
}

/// Opens a PDF, or makes one page from a picture.
fn document(path: &Path) -> Result<Retained<PDFDocument>> {
    if FileKind::of(path, false) == FileKind::Pdf {
        // SAFETY: the URL is a valid file URL and the document stays on this thread.
        let doc = unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &crate::url(path)) }
            .ok_or_else(|| unreadable(path))?;
        // SAFETY: `doc` is alive and only used on this thread.
        if unsafe { doc.isLocked() } {
            return Err(MacError::System(format!(
                "“{}” is protected by a password.",
                path.display()
            )));
        }
        return Ok(doc);
    }
    let image = NSImage::initWithContentsOfFile(
        NSImage::alloc(),
        &NSString::from_str(&path.to_string_lossy()),
    )
    .ok_or_else(|| unreadable(path))?;
    // SAFETY: the picture and the new objects are valid and stay on this thread.
    unsafe {
        let page =
            PDFPage::initWithImage(PDFPage::alloc(), &image).ok_or_else(|| unreadable(path))?;
        let doc = PDFDocument::init(PDFDocument::alloc());
        doc.insertPage_atIndex(&page, 0);
        Ok(doc)
    }
}

/// Number of pages of a PDF.
pub(crate) fn pages(path: &Path) -> ferret_core::Result<u32> {
    autoreleasepool(|_| {
        // SAFETY: the document was just opened and only used on this thread.
        let n = unsafe { document(path)?.pageCount() };
        u32::try_from(n).map_err(|_| unreadable(path).into())
    })
}

/// Copies some pages of a PDF into a new one.
fn some_pages(path: &Path, wanted: Pages, out: &Path, ctl: &Ctl) -> ferret_core::Result<bool> {
    let doc = document(path)?;
    // SAFETY: a plain initializer.
    let new = unsafe { PDFDocument::init(PDFDocument::alloc()) };
    for n in wanted.from..=wanted.to {
        ctl.check()?;
        // SAFETY: a page that is not there gives `None`, and the copy belongs to nobody.
        unsafe {
            let page = doc
                .pageAtIndex(n.saturating_sub(1) as usize)
                .ok_or_else(|| unreadable(path))?;
            new.insertPage_atIndex(&page.copy(), new.pageCount());
        }
    }
    // SAFETY: the URL is a valid file URL, and `doc` is alive while its pages are written.
    Ok(unsafe { new.writeToURL(&crate::url(out)) })
}

/// Writes the PDF with some or all pages turned to the right.
fn turned(path: &Path, degrees: u32, wanted: Option<Pages>, out: &Path) -> Result<bool> {
    let doc = document(path)?;
    // SAFETY: all indexes are below the page count, and everything stays on this thread.
    unsafe {
        for n in 0..doc.pageCount() {
            let number = n as u32 + 1;
            if wanted.is_none_or(|w| (w.from..=w.to).contains(&number))
                && let Some(page) = doc.pageAtIndex(n)
            {
                page.setRotation((page.rotation() + degrees as isize).rem_euclid(360));
            }
        }
        Ok(doc.writeToURL(&crate::url(out)))
    }
}

fn merge(sources: &[PathBuf], out: &Path, ctl: &Ctl) -> ferret_core::Result<bool> {
    // SAFETY: a plain initializer.
    let all = unsafe { PDFDocument::init(PDFDocument::alloc()) };
    // Pages draw from the document they came from, so those stay open until the end.
    let mut open = Vec::new();
    for (i, path) in sources.iter().enumerate() {
        ctl.check()?;
        ctl.report(i as u64, sources.len() as u64, path.to_string_lossy());
        let doc = document(path)?;
        // SAFETY: all indexes are below the page count, and the copies belong to nobody.
        unsafe {
            for n in 0..doc.pageCount() {
                if let Some(page) = doc.pageAtIndex(n) {
                    all.insertPage_atIndex(&page.copy(), all.pageCount());
                }
            }
        }
        open.push(doc);
    }
    // SAFETY: the URL is a valid file URL.
    Ok(unsafe { all.writeToURL(&crate::url(out)) })
}

/// Draws a page as pixels, for text recognition.
fn pixels(page: &PDFPage, size: CGSize) -> Option<CFRetained<CGImage>> {
    // About 200 dots per inch, less for posters.
    let scale = (200.0 / 72.0_f64).min(4000.0 / size.width.max(size.height));
    let context = canvas(
        (size.width * scale) as usize,
        (size.height * scale) as usize,
    )?;
    CGContext::scale_ctm(Some(&context), scale, scale);
    // SAFETY: the page and the context are valid and stay on this thread.
    unsafe { page.drawWithBox_toContext(PDFDisplayBox::CropBox, &context) };
    CGBitmapContextCreateImage(Some(&context))
}

/// Writes `text` invisibly over `place`, so that it can be found, selected and copied.
fn write_unseen(context: &CGContext, text: &str, place: CGRect) {
    let size = place.size.height.max(1.0);
    // SAFETY: the name is a font of macOS, the matrix may be null, and the attribute is a
    // constant of Core Text whose value is documented as a CTFont.
    let line = unsafe {
        let font = CTFont::with_name(
            &CFString::from_static_str("Helvetica"),
            size,
            std::ptr::null(),
        );
        let style = CFDictionary::<CFString, CFType>::from_slices(
            &[kCTFontAttributeName],
            &[font.as_ref()],
        );
        let Some(text) = CFAttributedString::new(
            None,
            Some(&CFString::from_str(text)),
            Some(style.as_opaque()),
        ) else {
            return;
        };
        CTLine::with_attributed_string(&text)
    };
    let none = std::ptr::null_mut();
    // SAFETY: null is allowed for the measurements that are not needed.
    let width = unsafe { line.typographic_bounds(none, none, none) };
    if width <= 0.0 {
        return;
    }
    // Stretched so that the text covers exactly the words in the picture.
    let stretch = CGAffineTransform {
        a: place.size.width / width,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    CGContext::set_text_drawing_mode(Some(context), CGTextDrawingMode::Invisible);
    CGContext::set_text_matrix(Some(context), stretch);
    let baseline = place.origin.y + size * 0.2;
    CGContext::set_text_position(Some(context), place.origin.x, baseline);
    // SAFETY: the line and the context are valid and stay on this thread.
    unsafe { line.draw(context) };
}

/// Copies every page and adds the recognized text to those that have none.
fn searchable(path: &Path, out: &Path, ctl: &Ctl) -> ferret_core::Result<()> {
    let doc = document(path)?;
    let url = CFURL::from_file_path(out).ok_or_else(unwritable)?;
    // SAFETY: a null box is allowed, since every page brings its own.
    let context = unsafe { CGPDFContextCreateWithURL(Some(&url), std::ptr::null(), None) }
        .ok_or_else(unwritable)?;
    // SAFETY: `doc` is alive and only used on this thread.
    let pages = unsafe { doc.pageCount() };
    let mut result = Ok(());
    for i in 0..pages {
        ctl.report(i as u64, pages as u64, "Recognizing text");
        result = ctl.check().and_then(|()| {
            autoreleasepool(|_| {
                // SAFETY: `i` is below the page count and the page stays on this thread.
                let (page, crop, turned) = unsafe {
                    let page = doc.pageAtIndex(i).ok_or_else(|| unreadable(path))?;
                    let crop = page.boundsForBox(PDFDisplayBox::CropBox);
                    let turned = page.rotation().rem_euclid(180) == 90;
                    (page, crop, turned)
                };
                let size = if turned {
                    CGSize::new(crop.size.height, crop.size.width)
                } else {
                    crop.size
                };
                // SAFETY: as above.
                let has_text =
                    unsafe { page.string() }.is_some_and(|t| !t.to_string().trim().is_empty());
                let lines = if has_text {
                    Vec::new()
                } else {
                    let image = pixels(&page, size).ok_or_else(|| unreadable(path))?;
                    crate::text::image_lines(&image)?
                };
                let sheet = CGRect::new(CGPoint::new(0.0, 0.0), size);
                // SAFETY: the box is a local that outlives the call, and the page and the
                // context are valid.
                unsafe {
                    CGContext::begin_page(Some(&context), &sheet);
                    CGContext::save_g_state(Some(&context));
                    page.drawWithBox_toContext(PDFDisplayBox::CropBox, &context);
                    CGContext::restore_g_state(Some(&context));
                }
                for (text, part) in lines {
                    let place = CGRect::new(
                        CGPoint::new(part.origin.x * size.width, part.origin.y * size.height),
                        CGSize::new(part.size.width * size.width, part.size.height * size.height),
                    );
                    write_unseen(&context, &text, place);
                }
                CGContext::end_page(Some(&context));
                Ok(())
            })
        });
        if result.is_err() {
            break;
        }
    }
    CGPDFContextClose(Some(&context));
    result
}

/// Writes a converted version of `sources` to `out`. See
/// [`ferret_core::platform::Platform::convert`].
pub(crate) fn convert(
    sources: &[PathBuf],
    to: &Conversion,
    out: &Path,
    ctl: &Ctl,
) -> ferret_core::Result<()> {
    let first = sources
        .first()
        .ok_or_else(|| ferret_core::CoreError::Invalid("Nothing is selected.".into()))?;
    autoreleasepool(|_| match to {
        Conversion::Image { format, max_side } => Ok(picture(first, *format, *max_side, out)?),
        Conversion::MergePdf { .. } => written(merge(sources, out, ctl)?),
        Conversion::SearchablePdf => searchable(first, out, ctl),
        Conversion::PdfPages { pages } => written(some_pages(first, *pages, out, ctl)?),
        Conversion::RotatePdf { degrees, pages } => written(turned(first, *degrees, *pages, out)?),
        Conversion::SplitPdf { .. } => Err(ferret_core::CoreError::Invalid(
            "A split needs a preview with its parts.".into(),
        )),
    })
}

fn written(done: bool) -> ferret_core::Result<()> {
    if done {
        Ok(())
    } else {
        Err(unwritable().into())
    }
}

/// True for pictures ImageIO reads as pixels.
pub(crate) fn is_photo(path: &Path) -> bool {
    FileKind::of(path, false) == FileKind::Image
        && !matches!(extension(path).as_str(), "svg" | "ico" | "icns" | "psd")
}
