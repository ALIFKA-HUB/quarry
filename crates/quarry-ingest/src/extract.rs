use std::fs::{File, OpenOptions};
use std::io::{Cursor, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::UNIX_EPOCH;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkipReason {
    Locked,
    Encrypted,
    Corrupted,
    EmptyText,
    BinaryOrOversized,
    UnsupportedExtension,
    PermissionDenied,
}

#[derive(Debug, Clone)]
pub struct ExtractedDoc {
    pub path_str: String,
    pub ext: String,
    pub modified_unix: u64,
    pub byte_size: u64,
    pub page_breaks: Vec<(u32, u32)>,
    pub text: String,
}

#[derive(Debug)]
pub enum ExtractOutcome {
    Indexed(ExtractedDoc),
    Skipped(SkipReason),
}

pub fn is_supported_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt" | "md" | "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "json"
            | "toml" | "yaml" | "yml" | "csv" | "c" | "cpp" | "h" | "hpp" | "java" | "go"
            | "pdf" | "docx"
    )
}

fn open_shared(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(0x07);
    }
    opts.open(path)
}

pub fn extract_path(path: &Path) -> ExtractOutcome {
    let Some(ext_os) = path.extension() else {
        return ExtractOutcome::Skipped(SkipReason::UnsupportedExtension);
    };
    let ext = ext_os.to_string_lossy().to_lowercase();
    if !is_supported_extension(&ext) {
        return ExtractOutcome::Skipped(SkipReason::UnsupportedExtension);
    }

    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => return classify_io_err(&e),
    };
    if !meta.is_file() {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    }
    let byte_size = meta.len();
    if byte_size > MAX_FILE_BYTES {
        return ExtractOutcome::Skipped(SkipReason::BinaryOrOversized);
    }
    if byte_size == 0 {
        return ExtractOutcome::Skipped(SkipReason::EmptyText);
    }

    let modified_unix = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());

    let mut file = match open_shared(path) {
        Ok(f) => f,
        Err(e) => return classify_io_err(&e),
    };

    let mut raw = Vec::with_capacity((byte_size as usize).min(1024 * 1024));
    if let Err(e) = file.read_to_end(&mut raw) {
        return classify_io_err(&e);
    }

    let path_str = path.to_string_lossy().replace('\\', "/");

    match ext.as_str() {
        "docx" => extract_docx_bytes(&raw, path_str, ext, modified_unix, byte_size),
        "pdf" => extract_pdf_bytes(&raw, path_str, ext, modified_unix, byte_size),
        _ => extract_text_bytes(&raw, path_str, ext, modified_unix, byte_size),
    }
}

fn classify_io_err(err: &std::io::Error) -> ExtractOutcome {
    if err.raw_os_error() == Some(32) || err.raw_os_error() == Some(33) {
        ExtractOutcome::Skipped(SkipReason::Locked)
    } else if err.kind() == std::io::ErrorKind::PermissionDenied {
        ExtractOutcome::Skipped(SkipReason::PermissionDenied)
    } else {
        ExtractOutcome::Skipped(SkipReason::Corrupted)
    }
}

fn extract_text_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    let head = &raw[..raw.len().min(8192)];
    if head.contains(&0) {
        return ExtractOutcome::Skipped(SkipReason::BinaryOrOversized);
    }
    let text = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(raw).into_owned(),
    };
    if text.trim().is_empty() {
        return ExtractOutcome::Skipped(SkipReason::EmptyText);
    }
    ExtractOutcome::Indexed(ExtractedDoc {
        path_str,
        ext,
        modified_unix,
        byte_size,
        page_breaks: Vec::new(),
        text,
    })
}

fn extract_docx_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    // Encrypted Office docs are stored in an OLE2 compound container
    if raw.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return ExtractOutcome::Skipped(SkipReason::Encrypted);
    }
    let Ok(mut archive) = ZipArchive::new(Cursor::new(raw)) else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };
    let Ok(mut xml_file) = archive.by_name("word/document.xml") else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };
    let mut xml_str = String::new();
    if xml_file.read_to_string(&mut xml_str).is_err() {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    }

    let mut reader = Reader::from_str(&xml_str);
    let mut out = String::new();
    let mut in_wt = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:t" {
                    in_wt = true;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                if name.as_ref() == b"w:t" {
                    in_wt = false;
                } else if name.as_ref() == b"w:p" {
                    out.push('\n');
                }
            }
            Ok(Event::Text(t)) if in_wt => {
                if let Ok(unescaped) = t.unescape() {
                    out.push_str(&unescaped);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return ExtractOutcome::Skipped(SkipReason::Corrupted),
            _ => {}
        }
    }

    if out.trim().is_empty() {
        ExtractOutcome::Skipped(SkipReason::EmptyText)
    } else {
        ExtractOutcome::Indexed(ExtractedDoc {
            path_str,
            ext,
            modified_unix,
            byte_size,
            page_breaks: Vec::new(),
            text: out,
        })
    }
}

fn extract_pdf_bytes(
    raw: &[u8],
    path_str: String,
    ext: String,
    modified_unix: u64,
    byte_size: u64,
) -> ExtractOutcome {
    if raw.windows(8).any(|w| w == b"/Encrypt") {
        return ExtractOutcome::Skipped(SkipReason::Encrypted);
    }
    let extracted = catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(raw)));
    let Ok(Ok(raw_text)) = extracted else {
        return ExtractOutcome::Skipped(SkipReason::Corrupted);
    };

    let mut clean_text = String::with_capacity(raw_text.len());
    let mut page_breaks = Vec::new();
    for (idx, page_chunk) in raw_text.split('\u{000C}').enumerate() {
        let page_num = (idx + 1) as u32;
        page_breaks.push((clean_text.len() as u32, page_num));
        clean_text.push_str(page_chunk);
        clean_text.push('\n');
    }

    if clean_text.trim().is_empty() {
        ExtractOutcome::Skipped(SkipReason::EmptyText)
    } else {
        ExtractOutcome::Indexed(ExtractedDoc {
            path_str,
            ext,
            modified_unix,
            byte_size,
            page_breaks,
            text: clean_text,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn build_minimal_pdf(text: &str) -> Vec<u8> {
        let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let obj1 = "1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n";
        let obj2 = "2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n";
        let obj3 = "3 0 obj << /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /MediaBox [0 0 612 792] /Contents 5 0 R >> endobj\n";
        let obj4 = "4 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj\n";
        let obj5 = format!(
            "5 0 obj << /Length {} >> stream\n{stream}\nendstream endobj\n",
            stream.len()
        );

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in [obj1, obj2, obj3, obj4, obj5.as_str()] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj.as_bytes());
        }
        let xref_pos = pdf.len();
        pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n")
                .as_bytes(),
        );
        pdf
    }

    #[test]
    fn extracts_docx_archive_and_rejects_binary_disguised_as_txt() {
        let dir = tempfile::tempdir().expect("tempdir");

        // 1. Valid .docx
        let docx_path = dir.path().join("materi.docx");
        {
            let f = File::create(&docx_path).expect("create docx");
            let mut zip = zip::ZipWriter::new(f);
            zip.start_file("word/document.xml", SimpleFileOptions::default())
                .expect("start xml");
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body><w:p><w:r><w:t>Catatan struktur data pohon biner</w:t></w:r></w:p></w:body>
                </w:document>"#,
            )
            .expect("write xml");
            zip.finish().expect("finish zip");
        }
        match extract_path(&docx_path) {
            ExtractOutcome::Indexed(doc) => {
                assert!(doc.text.contains("struktur data pohon biner"));
            }
            other => panic!("expected Indexed, got {other:?}"),
        }

        // 2. Binary file disguised as .txt
        let fake_txt = dir.path().join("binary.txt");
        std::fs::write(&fake_txt, b"hello\x00world\x00binary").expect("write fake txt");
        assert!(matches!(
            extract_path(&fake_txt),
            ExtractOutcome::Skipped(SkipReason::BinaryOrOversized)
        ));
    }

    #[test]
    fn handles_valid_encrypted_corrupt_pdf_and_empty_or_unsupported_files() {
        let dir = tempfile::tempdir().expect("tempdir");

        // Valid minimal PDF
        let pdf_path = dir.path().join("kuliah.pdf");
        std::fs::write(&pdf_path, build_minimal_pdf("Termodinamika Entropi")).expect("write pdf");
        match extract_path(&pdf_path) {
            ExtractOutcome::Indexed(doc) => {
                assert!(doc.text.contains("Termodinamika"));
                assert!(!doc.page_breaks.is_empty());
            }
            other => panic!("expected Indexed PDF, got {other:?}"),
        }

        // Encrypted PDF
        let enc_pdf = dir.path().join("secret.pdf");
        std::fs::write(&enc_pdf, b"%PDF-1.4\n/Encrypt 1 0 R\n%%EOF").expect("write enc");
        assert!(matches!(
            extract_path(&enc_pdf),
            ExtractOutcome::Skipped(SkipReason::Encrypted)
        ));

        // Corrupt PDF
        let bad_pdf = dir.path().join("broken.pdf");
        std::fs::write(&bad_pdf, b"%PDF-1.4\ngarbage_not_valid_pdf").expect("write bad");
        assert!(matches!(
            extract_path(&bad_pdf),
            ExtractOutcome::Skipped(SkipReason::Corrupted)
        ));

        // Empty file & unsupported extension
        let empty_md = dir.path().join("empty.md");
        std::fs::write(&empty_md, b"").expect("write empty");
        assert!(matches!(
            extract_path(&empty_md),
            ExtractOutcome::Skipped(SkipReason::EmptyText)
        ));

        let exe_file = dir.path().join("app.exe");
        std::fs::write(&exe_file, b"MZ").expect("write exe");
        assert!(matches!(
            extract_path(&exe_file),
            ExtractOutcome::Skipped(SkipReason::UnsupportedExtension)
        ));

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let locked_path = dir.path().join("locked.txt");
            std::fs::write(&locked_path, "exclusive content").expect("write locked");
            let _exclusive = OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&locked_path)
                .expect("open exclusively");
            assert!(matches!(
                extract_path(&locked_path),
                ExtractOutcome::Skipped(SkipReason::Locked)
            ));
        }
    }
}
