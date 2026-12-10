pub mod ocr;

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use calamine::{open_workbook_auto, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use zip::ZipArchive;

use crate::db::ExtractedChunk;
use crate::extractor::ocr::default_ocr_engine;

const CHUNK_SIZE_CHARS: usize = 4_000;
const CHUNK_OVERLAP_CHARS: usize = 200;
const MAX_TOTAL_CHARS: usize = 2_000_000; // 2M chars safety cap per file

#[derive(Debug)]
pub enum ExtractionOutcome {
    Extracted(Vec<ExtractedChunk>),
    MetadataOnly,
    Error(String),
}

pub fn extract_file_content(path: &Path, extension: &str) -> ExtractionOutcome {
    extract_file_content_with_options(path, extension, false)
}

pub fn extract_file_content_with_options(
    path: &Path,
    extension: &str,
    ocr_enabled: bool,
) -> ExtractionOutcome {
    match extension.to_lowercase().as_str() {
        "txt" | "md" | "markdown" | "log" | "rs" | "ts" | "tsx" | "js" | "py" | "toml" | "yaml"
        | "yml" => extract_plain_text(path),
        "json" => extract_json(path),
        "csv" => extract_csv(path),
        "pdf" => extract_pdf(path, ocr_enabled),
        "docx" => extract_docx(path),
        "xlsx" | "xls" | "ods" => extract_xlsx(path),
        "pptx" => extract_pptx(path),
        "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "webp" if ocr_enabled => {
            extract_image_ocr(path)
        }
        _ => ExtractionOutcome::MetadataOnly,
    }
}

fn extract_plain_text(path: &Path) -> ExtractionOutcome {
    match std::fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).to_string();
            ExtractionOutcome::Extracted(chunk_text(&text, None))
        }
        Err(e) => ExtractionOutcome::Error(format!("Failed to read text file: {e}")),
    }
}

fn extract_json(path: &Path) -> ExtractionOutcome {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to read JSON file: {e}")),
    };
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(val) => {
            let mut out = String::new();
            flatten_json("", &val, &mut out);
            ExtractionOutcome::Extracted(chunk_text(&out, Some("json")))
        }
        Err(e) => ExtractionOutcome::Error(format!("Invalid JSON: {e}")),
    }
}

fn flatten_json(prefix: &str, value: &serde_json::Value, out: &mut String) {
    if out.len() >= MAX_TOTAL_CHARS {
        return;
    }
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json(&next, v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for (idx, v) in arr.iter().enumerate() {
                let next = format!("{prefix}[{idx}]");
                flatten_json(&next, v, out);
            }
        }
        serde_json::Value::String(s) => {
            out.push_str(prefix);
            out.push_str(": ");
            out.push_str(s);
            out.push('\n');
        }
        serde_json::Value::Number(n) => {
            out.push_str(prefix);
            out.push_str(": ");
            out.push_str(&n.to_string());
            out.push('\n');
        }
        serde_json::Value::Bool(b) => {
            out.push_str(prefix);
            out.push_str(": ");
            out.push_str(if *b { "true" } else { "false" });
            out.push('\n');
        }
        serde_json::Value::Null => {}
    }
}

fn extract_csv(path: &Path) -> ExtractionOutcome {
    let mut rdr = match csv::ReaderBuilder::new().flexible(true).from_path(path) {
        Ok(r) => r,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to open CSV: {e}")),
    };

    let mut out = String::new();
    if let Ok(headers) = rdr.headers() {
        let header_line: Vec<&str> = headers.iter().collect();
        out.push_str(&header_line.join(" | "));
        out.push('\n');
    }

    for result in rdr.records() {
        if out.len() >= MAX_TOTAL_CHARS {
            break;
        }
        match result {
            Ok(rec) => {
                let row: Vec<&str> = rec.iter().collect();
                out.push_str(&row.join(" | "));
                out.push('\n');
            }
            Err(e) => {
                return ExtractionOutcome::Error(format!("CSV parse error: {e}"));
            }
        }
    }

    ExtractionOutcome::Extracted(chunk_text(&out, Some("csv")))
}

fn extract_image_ocr(path: &Path) -> ExtractionOutcome {
    let engine = default_ocr_engine();
    if !engine.is_available() {
        return ExtractionOutcome::MetadataOnly;
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to read image metadata: {e}")),
    };
    if meta.len() > 25 * 1024 * 1024 {
        return ExtractionOutcome::MetadataOnly;
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to read image: {e}")),
    };
    match engine.recognize_image_bytes(&bytes) {
        Ok(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                ExtractionOutcome::Extracted(vec![])
            } else {
                ExtractionOutcome::Extracted(chunk_text(trimmed, Some("ocr")))
            }
        }
        Err(_) => ExtractionOutcome::MetadataOnly,
    }
}

fn extract_scanned_pdf_ocr(path: &Path) -> Option<String> {
    let engine = default_ocr_engine();
    if !engine.is_available() {
        return None;
    }
    let doc = lopdf::Document::load(path).ok()?;
    let mut combined = String::new();
    let mut scanned_images = 0usize;

    for obj in doc.objects.values() {
        if scanned_images >= 15 || combined.len() >= MAX_TOTAL_CHARS {
            break;
        }
        if let lopdf::Object::Stream(ref stream) = obj {
            let is_image = stream
                .dict
                .get(b"Subtype")
                .ok()
                .and_then(|o| o.as_name().ok())
                .map(|n| n == b"Image")
                .unwrap_or(false);
            if !is_image {
                continue;
            }
            // Directly recognize DCTDecode (JPEG) or JPXDecode embedded image streams
            let filter_is_jpeg = stream
                .dict
                .get(b"Filter")
                .ok()
                .and_then(|o| o.as_name().ok())
                .map(|n| n == b"DCTDecode" || n == b"JPXDecode")
                .unwrap_or(false);
            if !filter_is_jpeg || stream.content.len() < 256 || stream.content.len() > 15 * 1024 * 1024
            {
                continue;
            }
            scanned_images += 1;
            if let Ok(text) = engine.recognize_image_bytes(&stream.content) {
                let t = text.trim();
                if !t.is_empty() {
                    if !combined.is_empty() {
                        combined.push_str("\n\n");
                    }
                    combined.push_str(t);
                }
            }
        }
    }

    if combined.trim().is_empty() {
        None
    } else {
        Some(combined)
    }
}

fn extract_pdf(path: &Path, ocr_enabled: bool) -> ExtractionOutcome {
    let path_buf = path.to_path_buf();
    let res = std::panic::catch_unwind(move || pdf_extract::extract_text(&path_buf));
    match res {
        Ok(Ok(text)) => {
            let trimmed = text.trim();
            if trimmed.chars().filter(|c| !c.is_whitespace()).count() < 20 {
                if ocr_enabled {
                    if let Some(ocr_text) = extract_scanned_pdf_ocr(path) {
                        return ExtractionOutcome::Extracted(chunk_text(&ocr_text, Some("pdf_ocr")));
                    }
                }
                if trimmed.is_empty() {
                    return ExtractionOutcome::Extracted(vec![]);
                }
            }
            ExtractionOutcome::Extracted(chunk_text(trimmed, Some("pdf")))
        }
        Ok(Err(e)) => {
            if ocr_enabled {
                if let Some(ocr_text) = extract_scanned_pdf_ocr(path) {
                    return ExtractionOutcome::Extracted(chunk_text(&ocr_text, Some("pdf_ocr")));
                }
            }
            ExtractionOutcome::Error(format!("PDF extraction failed: {e}"))
        }
        Err(_) => ExtractionOutcome::Error("PDF parser encountered malformed PDF structure".to_string()),
    }
}

fn extract_docx(path: &Path) -> ExtractionOutcome {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to open DOCX: {e}")),
    };
    let mut archive = match ZipArchive::new(BufReader::new(file)) {
        Ok(a) => a,
        Err(e) => return ExtractionOutcome::Error(format!("Invalid DOCX archive: {e}")),
    };

    let mut xml_str = String::new();
    match archive.by_name("word/document.xml") {
        Ok(mut entry) => {
            if let Err(e) = entry.read_to_string(&mut xml_str) {
                return ExtractionOutcome::Error(format!("Failed to read DOCX XML: {e}"));
            }
        }
        Err(e) => return ExtractionOutcome::Error(format!("Missing word/document.xml: {e}")),
    }

    let text = extract_xml_text(&xml_str, b"w:t", b"w:p");
    ExtractionOutcome::Extracted(chunk_text(&text, Some("docx")))
}

fn extract_pptx(path: &Path) -> ExtractionOutcome {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to open PPTX: {e}")),
    };
    let mut archive = match ZipArchive::new(BufReader::new(file)) {
        Ok(a) => a,
        Err(e) => return ExtractionOutcome::Error(format!("Invalid PPTX archive: {e}")),
    };

    let mut slide_names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
        .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
        .collect();
    slide_names.sort();

    let mut chunks = Vec::new();
    let mut next_index = 0i64;

    for (slide_num, name) in slide_names.iter().enumerate() {
        let mut xml_str = String::new();
        if let Ok(mut entry) = archive.by_name(name) {
            if entry.read_to_string(&mut xml_str).is_ok() {
                let slide_text = extract_xml_text(&xml_str, b"a:t", b"a:p");
                if !slide_text.trim().is_empty() {
                    let label = format!("Slide {}", slide_num + 1);
                    for mut c in chunk_text(&slide_text, Some(&label)) {
                        c.chunk_index = next_index;
                        next_index += 1;
                        chunks.push(c);
                    }
                }
            }
        }
    }

    ExtractionOutcome::Extracted(chunks)
}

fn extract_xlsx(path: &Path) -> ExtractionOutcome {
    let mut workbook = match open_workbook_auto(path) {
        Ok(wb) => wb,
        Err(e) => return ExtractionOutcome::Error(format!("Failed to open spreadsheet: {e}")),
    };

    let sheet_names = workbook.sheet_names().to_vec();
    let mut chunks = Vec::new();
    let mut next_index = 0i64;

    for sheet in sheet_names {
        if let Ok(range) = workbook.worksheet_range(&sheet) {
            let mut sheet_text = format!("Sheet: {sheet}\n");
            for row in range.rows() {
                if sheet_text.len() >= MAX_TOTAL_CHARS {
                    break;
                }
                let cells: Vec<String> = row
                    .iter()
                    .map(|c| c.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .collect();
                if !cells.is_empty() {
                    sheet_text.push_str(&cells.join(" | "));
                    sheet_text.push('\n');
                }
            }
            for mut c in chunk_text(&sheet_text, Some(&sheet)) {
                c.chunk_index = next_index;
                next_index += 1;
                chunks.push(c);
            }
        }
    }

    ExtractionOutcome::Extracted(chunks)
}

fn extract_xml_text(xml: &str, text_tag: &[u8], para_tag: &[u8]) -> String {
    let mut reader = XmlReader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut in_text = false;
    let mut out = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if e.name().as_ref() == text_tag {
                    in_text = true;
                }
            }
            Ok(Event::End(e)) => {
                if e.name().as_ref() == text_tag {
                    in_text = false;
                } else if e.name().as_ref() == para_tag {
                    out.push('\n');
                }
            }
            Ok(Event::Text(e)) if in_text => {
                if let Ok(t) = e.unescape() {
                    out.push_str(&t);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

pub fn chunk_text(text: &str, page_or_section: Option<&str>) -> Vec<ExtractedChunk> {
    let capped: String = text.chars().take(MAX_TOTAL_CHARS).collect();
    let chars: Vec<char> = capped.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }

    let mut chunks = Vec::new();
    let mut start = 0usize;
    let mut idx = 0i64;

    while start < chars.len() {
        let end = (start + CHUNK_SIZE_CHARS).min(chars.len());
        let slice: String = chars[start..end].iter().collect();
        let trimmed = slice.trim().to_string();
        if !trimmed.is_empty() {
            let char_count = trimmed.chars().count() as i64;
            chunks.push(ExtractedChunk {
                chunk_index: idx,
                content_text: trimmed,
                page_or_section: page_or_section.map(|s| s.to_string()),
                char_count,
            });
            idx += 1;
        }
        if end == chars.len() {
            break;
        }
        start = end.saturating_sub(CHUNK_OVERLAP_CHARS);
    }

    chunks
}
