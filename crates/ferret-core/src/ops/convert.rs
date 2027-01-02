//! Names and checks for converted files. The conversion itself is native.

use crate::files::{FileKind, extension};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// Picture formats Ferret can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ImageFormat {
    /// JPEG.
    Jpeg,
    /// PNG.
    Png,
    /// HEIC.
    Heic,
    /// TIFF.
    Tiff,
}

impl ImageFormat {
    /// File name extension.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Heic => "heic",
            Self::Tiff => "tiff",
        }
    }
}

/// Pages of a PDF, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Pages {
    /// First page.
    pub from: u32,
    /// Last page.
    pub to: u32,
}

impl std::fmt::Display for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.from == self.to {
            write!(f, "page {}", self.from)
        } else {
            write!(f, "pages {}-{}", self.from, self.to)
        }
    }
}

/// What to make from the chosen files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Conversion {
    /// Pictures in another format or size.
    Image {
        /// Format.
        format: ImageFormat,
        /// Longest side in pixels; smaller pictures keep their size.
        max_side: Option<u32>,
    },
    /// One PDF from several PDFs and pictures, in the given order.
    MergePdf {
        /// File name.
        name: String,
    },
    /// A PDF whose scanned text can be searched and copied.
    SearchablePdf,
    /// Several PDFs with this many pages each. The preview turns it into one
    /// [`Conversion::PdfPages`] for each.
    SplitPdf {
        /// Pages in each new PDF.
        every: u32,
    },
    /// A PDF with some pages of another.
    PdfPages {
        /// Pages.
        pages: Pages,
    },
    /// A PDF with turned pages.
    RotatePdf {
        /// To the right: 90, 180 or 270.
        degrees: u32,
        /// Pages to turn, or all.
        pages: Option<Pages>,
    },
}

impl Conversion {
    /// True when all sources end up in one file.
    pub(crate) fn joins(&self) -> bool {
        matches!(self, Self::MergePdf { .. })
    }

    /// Refuses files this conversion cannot read.
    pub(crate) fn check(&self, source: &Path) -> Result<()> {
        let kind = FileKind::of(source, source.is_dir());
        let picture = kind == FileKind::Image && extension(source) != "svg";
        let fits = match self {
            Self::Image { max_side, .. } => {
                if max_side.is_some_and(|n| !(16..=20_000).contains(&n)) {
                    return Err(CoreError::Invalid(
                        "Choose a size between 16 and 20,000 pixels.".into(),
                    ));
                }
                picture
            }
            Self::MergePdf { .. } | Self::SearchablePdf => picture || kind == FileKind::Pdf,
            Self::SplitPdf { every: 0 } => {
                return Err(CoreError::Invalid(
                    "Each part needs at least one page.".into(),
                ));
            }
            Self::RotatePdf { degrees, .. } if !matches!(degrees, 90 | 180 | 270) => {
                return Err(CoreError::Invalid(
                    "Pages can be turned by 90, 180 or 270 degrees.".into(),
                ));
            }
            Self::SplitPdf { .. } | Self::PdfPages { .. } | Self::RotatePdf { .. } => {
                kind == FileKind::Pdf
            }
        };
        if fits {
            Ok(())
        } else {
            Err(CoreError::Invalid(format!(
                "“{}” cannot be converted this way.",
                source.display()
            )))
        }
    }

    /// Turns a split of a PDF with `count` pages into its parts, and checks chosen pages.
    pub(crate) fn parts(&self, count: u32) -> Result<Vec<Self>> {
        const MOST: u32 = 2000;
        let chosen = match self {
            Self::SplitPdf { every } => {
                if count <= *every {
                    return Err(CoreError::Invalid(format!(
                        "This PDF has only {count} page{}, so there is nothing to split.",
                        if count == 1 { "" } else { "s" }
                    )));
                }
                if count.div_ceil(*every) > MOST {
                    return Err(CoreError::Invalid(format!(
                        "This would make more than {MOST} files. Choose more pages for each."
                    )));
                }
                let part = |from: u32| Self::PdfPages {
                    pages: Pages {
                        from,
                        to: from.saturating_add(every - 1).min(count),
                    },
                };
                return Ok((1..=count).step_by(*every as usize).map(part).collect());
            }
            Self::PdfPages { pages } => Some(pages),
            Self::RotatePdf { pages, .. } => pages.as_ref(),
            _ => None,
        };
        if let Some(p) = chosen
            && (p.from == 0 || p.from > p.to || p.to > count)
        {
            return Err(CoreError::Invalid(format!(
                "Choose pages between 1 and {count}."
            )));
        }
        Ok(vec![self.clone()])
    }

    /// True when the pages of the PDF have to be counted first.
    pub(crate) fn needs_pages(&self) -> bool {
        matches!(
            self,
            Self::SplitPdf { .. } | Self::PdfPages { .. } | Self::RotatePdf { .. }
        )
    }

    /// Name of the result for `stem`.
    pub(crate) fn name(&self, stem: &str) -> String {
        match self {
            Self::Image {
                format,
                max_side: Some(n),
            } => format!("{stem} {n}px.{}", format.extension()),
            Self::Image { format, .. } => format!("{stem}.{}", format.extension()),
            Self::MergePdf { name } if name.to_lowercase().ends_with(".pdf") => name.clone(),
            Self::MergePdf { name } => format!("{name}.pdf"),
            Self::SearchablePdf => format!("{stem} searchable.pdf"),
            Self::SplitPdf { .. } => format!("{stem}.pdf"),
            Self::PdfPages { pages } => format!("{stem} {pages}.pdf"),
            Self::RotatePdf { .. } => format!("{stem} turned.pdf"),
        }
    }
}
