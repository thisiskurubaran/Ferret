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
        }
    }
}
