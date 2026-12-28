//! Getting searchable text out of files. All input is untrusted: sizes are capped
//! and nothing in a file is ever executed.

use crate::error::IoContext;
use crate::files::{FileKind, extension};
use crate::{CoreError, Result};
use quick_xml::events::Event;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Text kept per file.
pub const MAX_TEXT: usize = 1 << 20;
const MAX_FILE: u64 = 100 << 20;
const MAX_IMAGE: u64 = 40 << 20;

/// Native text extraction.
pub trait TextProvider: Send + Sync {
    /// Text of a PDF, at most `limit` bytes.
    fn pdf_text(&self, path: &Path, limit: usize) -> Result<String>;
    /// Text visible in a picture, recognised on this Mac.
    fn image_text(&self, path: &Path) -> Result<String>;
}

/// A provider for tests and platforms without native extraction.
pub struct NoProvider;

impl TextProvider for NoProvider {
    fn pdf_text(&self, _: &Path, _: usize) -> Result<String> {
        Ok(String::new())
    }
    fn image_text(&self, _: &Path) -> Result<String> {
        Ok(String::new())
    }
}

/// Folders with code that tools wrote or downloaded.
const GENERATED_FOLDERS: &[&str] = &[
    "pods",
    "carthage",
    "vendor",
    "third_party",
    "bower_components",
    "site-packages",
    "__pycache__",
    "venv",
    "build",
    "dist",
    "out",
    "obj",
    "generated",
    "coverage",
];

/// Lists of exact package versions, written by package managers.
const LOCK_FILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "go.sum",
];

/// True for code below `root` that a tool wrote or downloaded, judged by its place and name.
/// Documents, PDF files and pictures never count.
pub fn is_generated(path: &Path, root: &Path, kind: FileKind) -> bool {
    if !matches!(kind, FileKind::Code | FileKind::Other) {
        return false;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if LOCK_FILES.contains(&name.as_str())
        || [".lock", ".map", ".min.js", ".min.css", ".pb.go", "_pb2.py"]
            .iter()
            .any(|end| name.ends_with(end))
    {
        return true;
    }
    path.strip_prefix(root)
        .ok()
        .and_then(Path::parent)
        .is_some_and(|folders| {
            folders.iter().any(|f| {
                let f = f.to_string_lossy().to_lowercase();
                GENERATED_FOLDERS.contains(&f.as_str())
            })
        })
}

/// True when the first lines of code say that a tool wrote it.
pub fn says_generated(text: &str, kind: FileKind) -> bool {
    kind == FileKind::Code
        && text.lines().take(30).any(|l| {
            l.contains("@generated") || l.contains("generated") && l.contains("DO NOT EDIT")
        })
}

/// True when [`extract`] can find text in this kind of file.
pub fn is_supported(path: &Path, kind: FileKind, size: u64, ocr: bool) -> bool {
    if size == 0 || size > MAX_FILE {
        return false;
    }
    match kind {
        FileKind::Pdf | FileKind::Code => true,
        FileKind::Document => !matches!(
            extension(path).as_str(),
            "doc" | "xls" | "ppt" | "pages" | "numbers" | "key" | "epub"
        ),
        FileKind::Image => ocr && size <= MAX_IMAGE && extension(path) != "svg",
        FileKind::Other => size <= 1 << 20,
        _ => false,
    }
}

/// Extracts text. Returns an empty string when there is none.
pub fn extract(path: &Path, kind: FileKind, provider: &dyn TextProvider) -> Result<String> {
    let mut text = match (kind, extension(path).as_str()) {
        (FileKind::Pdf, _) => provider.pdf_text(path, MAX_TEXT)?,
        (FileKind::Image, _) => provider.image_text(path)?,
        (_, "docx") => office(path, |n| {
            n == "word/document.xml"
                || n.starts_with("word/footnotes")
                || n.starts_with("word/header")
        })?,
        (_, "pptx") => office(path, |n| {
            n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/notesSlide")
        })?,
        (_, "xlsx") => office(path, |n| {
            n == "xl/sharedStrings.xml"
                || n == "xl/workbook.xml"
                || n.starts_with("xl/worksheets/sheet")
        })?,
        (_, "odt" | "ods" | "odp") => office(path, |n| n == "content.xml")?,
        (_, "rtf") => rtf(&read_plain(path)?),
        _ => read_plain(path)?,
    };
    truncate(&mut text, MAX_TEXT);
    Ok(text)
}

/// Shortens a string at a character boundary.
pub fn truncate(s: &mut String, max: usize) {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
}

fn read_plain(path: &Path) -> Result<String> {
    let mut raw = Vec::new();
    File::open(path)
        .at(path)?
        .take(MAX_TEXT as u64 + 4)
        .read_to_end(&mut raw)
        .at(path)?;
    if let Some(rest) = raw.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if raw.iter().take(8192).any(|b| *b == 0) {
        return Ok(String::new()); // binary
    }
    match std::str::from_utf8(&raw) {
        Ok(s) => Ok(s.to_owned()),
        // A cut-off last character is fine; otherwise assume an old one-byte encoding.
        Err(e) if raw.len() - e.valid_up_to() < 4 => {
            Ok(String::from_utf8_lossy(&raw[..e.valid_up_to()]).into_owned())
        }
        Err(_) => Ok(raw.iter().map(|b| *b as char).collect()),
    }
}

/// Text nodes of the matching XML parts of an office document.
fn office(path: &Path, wanted: impl Fn(&str) -> bool) -> Result<String> {
    let bad = |e: &dyn std::fmt::Display| CoreError::Archive(format!("{}: {e}", path.display()));
    let mut zip =
        zip::ZipArchive::new(BufReader::new(File::open(path).at(path)?)).map_err(|e| bad(&e))?;
    let mut parts: Vec<(u32, String, usize)> = Vec::new();
    for i in 0..zip.len() {
        let part = zip.by_index(i).map_err(|e| bad(&e))?;
        let name = part.name().map_err(|e| bad(&e))?.to_string();
        if name.ends_with(".xml") && wanted(&name) {
            let digits: String = name.chars().filter(char::is_ascii_digit).collect();
            parts.push((digits.parse().unwrap_or(0), name, i));
        }
    }
    parts.sort();
    let mut out = String::new();
    for (_, name, i) in parts {
        let part = zip.by_index(i).map_err(|e| bad(&e))?;
        // The cap also stops zip bombs.
        let xml = BufReader::new(part.take(32 << 20));
        xml_text(xml, name.starts_with("xl/worksheets"), &mut out).map_err(|e| bad(&e))?;
        out.push('\n');
        if out.len() >= MAX_TEXT {
            break;
        }
    }
    Ok(out)
}

/// Appends text nodes. In worksheets, shared-string cells hold only an index, so
/// they are skipped; their text comes from `sharedStrings.xml`.
fn xml_text(
    from: impl std::io::BufRead,
    worksheet: bool,
    out: &mut String,
) -> std::result::Result<(), quick_xml::Error> {
    let mut reader = quick_xml::Reader::from_reader(from);
    let mut buf = Vec::new();
    let mut shared = false;
    let mut formula = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if worksheet => match e.local_name().as_ref() {
                "c" => {
                    shared = e
                        .attributes()
                        .flatten()
                        .any(|a| a.key.as_ref() == "t" && a.value.as_ref() == "s")
                }
                "f" => formula = true,
                _ => {}
            },
            Event::Text(t) if !shared && !formula => out.push_str(&t.xml10_content()),
            Event::CData(t) => out.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if !shared && !formula => {
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    out.push(c);
                } else {
                    out.push_str(match r.xml10_content().as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => "",
                    });
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "p" | "h" | "si" | "c" | "tr" | "br" | "tab" => out.push('\n'),
                "f" => formula = false,
                _ => {}
            },
            Event::Empty(e) if matches!(e.local_name().as_ref(), "br" | "tab" | "s") => {
                out.push(' ')
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
        if out.len() >= MAX_TEXT {
            return Ok(());
        }
        buf.clear();
    }
}

/// Plain text of a rich-text file: enough for search, not for display.
fn rtf(src: &str) -> String {
    let mut out = String::new();
    let mut chars = src.chars().peekable();
    let mut depth = 0i32;
    let mut skip: Option<i32> = None;
    while let Some(c) = chars.next() {
        match c {
            '{' => depth += 1,
            '}' => {
                if skip == Some(depth) {
                    skip = None;
                }
                depth -= 1;
            }
            '\\' => match chars.peek().copied() {
                Some('\'') => {
                    chars.next();
                    let hex: String = chars.by_ref().take(2).collect();
                    if skip.is_none()
                        && let Ok(b) = u8::from_str_radix(&hex, 16)
                    {
                        out.push(b as char);
                    }
                }
                Some('*') => {
                    chars.next();
                    skip = skip.or(Some(depth));
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    let mut word = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_alphabetic) {
                        word.push(c);
                    }
                    let mut arg = String::new();
                    while let Some(c) = chars.next_if(|c| c.is_ascii_digit() || *c == '-') {
                        arg.push(c);
                    }
                    chars.next_if_eq(&' ');
                    match word.as_str() {
                        "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" => {
                            skip = skip.or(Some(depth))
                        }
                        "par" | "line" | "tab" | "cell" if skip.is_none() => out.push('\n'),
                        "u" if skip.is_none() => {
                            let n: i32 = arg.parse().unwrap_or(0);
                            out.extend(char::from_u32((n & 0xFFFF) as u32));
                            chars.next(); // fallback character
                        }
                        _ => {}
                    }
                }
                Some(c) => {
                    chars.next();
                    if skip.is_none() {
                        out.push(c);
                    }
                }
                None => {}
            },
            '\r' | '\n' => {}
            c if skip.is_none() => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(path: &Path, parts: &[(&str, &str)]) -> std::io::Result<()> {
        let mut z = zip::ZipWriter::new(File::create(path)?);
        for (name, body) in parts {
            z.start_file(*name, zip::write::SimpleFileOptions::default())?;
            z.write_all(body.as_bytes())?;
        }
        z.finish()?;
        Ok(())
    }

    #[test]
    fn reads_office_files() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let docx = dir.path().join("a.docx");
        zip_with(
            &docx,
            &[
                (
                    "word/document.xml",
                    "<w:document><w:p><w:r><w:t>Tom &amp; Ann&#233;</w:t></w:r></w:p><w:p><w:t>Budget</w:t></w:p></w:document>",
                ),
                ("word/styles.xml", "<x>hidden</x>"),
            ],
        )?;
        let text = extract(&docx, FileKind::Document, &NoProvider)?;
        assert!(text.contains("Tom & Anné\n"), "{text}");
        assert!(text.contains("Budget") && !text.contains("hidden"));

        let xlsx = dir.path().join("a.xlsx");
        zip_with(
            &xlsx,
            &[
                ("xl/sharedStrings.xml", "<sst><si><t>Revenue</t></si></sst>"),
                (
                    "xl/worksheets/sheet1.xml",
                    "<s><c t=\"s\"><v>0</v></c><c><f>SUM(A1)</f><v>4217</v></c></s>",
                ),
            ],
        )?;
        let text = extract(&xlsx, FileKind::Document, &NoProvider)?;
        assert!(
            text.contains("Revenue") && text.contains("4217") && !text.contains("SUM"),
            "{text}"
        );

        let pptx = dir.path().join("a.pptx");
        zip_with(
            &pptx,
            &[("ppt/slides/slide1.xml", "<p><a:t>Roadmap</a:t></p>")],
        )?;
        assert!(extract(&pptx, FileKind::Document, &NoProvider)?.contains("Roadmap"));
        Ok(())
    }

    #[test]
    fn reads_rtf_and_skips_binary() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let r = dir.path().join("a.rtf");
        std::fs::write(
            &r,
            r"{\rtf1{\fonttbl{\f0 Helvetica;}}\f0 Hello \b world\b0\par caf\'e9}",
        )?;
        let text = extract(&r, FileKind::Document, &NoProvider)?;
        assert!(
            text.contains("Hello world") && text.contains("café") && !text.contains("Helvetica"),
            "{text}"
        );
        let b = dir.path().join("b.bin");
        std::fs::write(&b, [1u8, 0, 2, 3])?;
        assert_eq!(extract(&b, FileKind::Other, &NoProvider)?, "");
        Ok(())
    }

    #[test]
    fn damaged_office_file_is_an_error_not_a_crash()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("a.docx");
        std::fs::write(&p, "not a zip")?;
        assert!(extract(&p, FileKind::Document, &NoProvider).is_err());
        Ok(())
    }
}
