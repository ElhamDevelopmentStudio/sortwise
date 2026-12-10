use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use lopdf::{dictionary, Document, Object, Stream};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use sortwise_lib::db::Database;
use sortwise_lib::jobs::JobRunner;
use sortwise_lib::scanner::{
    canonicalize_clean, default_exclude_patterns, ensure_within_roots, scan_folder,
};
use sortwise_lib::search::{get_file_details, search_local_fts5, SearchFilters};

fn write_minimal_docx(path: &Path, paragraph: &str) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    zip.start_file("word/document.xml", options).unwrap();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body><w:p><w:r><w:t>{paragraph}</w:t></w:r></w:p></w:body>
        </w:document>"#
    );
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn write_minimal_pptx(path: &Path, slide_text: &str) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    zip.start_file("ppt/slides/slide1.xml", options).unwrap();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
               xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
          <p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{slide_text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>
        </p:sld>"#
    );
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn write_minimal_xlsx(path: &Path, cell_text: &str) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();

    zip.start_file("[Content_Types].xml", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
          <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
        </Types>"#,
    )
    .unwrap();

    zip.start_file("_rels/.rels", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
        </Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/workbook.xml", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
                  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
          <sheets><sheet name="Benchmarks" sheetId="1" r:id="rId1"/></sheets>
        </workbook>"#,
    )
    .unwrap();

    zip.start_file("xl/_rels/workbook.xml.rels", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
        </Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/worksheets/sheet1.xml", options).unwrap();
    let sheet_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <sheetData>
            <row r="1"><c r="A1" t="inlineStr"><is><t>{cell_text}</t></is></c></row>
          </sheetData>
        </worksheet>"#
    );
    zip.write_all(sheet_xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn write_minimal_pdf(path: &Path, text: &str) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });
    let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(path).unwrap();
}

#[test]
fn phase1_end_to_end_indexing_pause_resume_idempotency_and_fts5() {
    let dir = TempDir::new().unwrap();
    let root = canonicalize_clean(dir.path()).unwrap();

    // Create fixture files
    fs::write(
        root.join("novelova_spec.md"),
        "# Novelova Specification\nDiscusses resumable audiobook generation and SSE streaming.",
    )
    .unwrap();
    fs::write(
        root.join("config.json"),
        r#"{"project": "Sortwise", "engine": "sqlite_fts5_local"}"#,
    )
    .unwrap();
    fs::write(
        root.join("metrics.csv"),
        "model,rtf,batch_size\nQwen3-TTS,0.18,16\n",
    )
    .unwrap();
    write_minimal_docx(
        &root.join("architecture_notes.docx"),
        "Novelova migration from polling to Server-Sent Events.",
    );
    write_minimal_pptx(
        &root.join("roadmap_deck.pptx"),
        "Phase One Local Indexing Milestone",
    );
    write_minimal_xlsx(&root.join("tts_benchmarks.xlsx"), "Qwen3BatchOptimization");
    write_minimal_pdf(&root.join("thesis_proposal.pdf"), "ResumableSynthesisPipeline");
    fs::write(root.join("corrupt.pdf"), b"NOT A REAL PDF FILE %%%").unwrap();
    fs::write(root.join("diagram_preview.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();

    // Excluded directory must be skipped
    fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    fs::write(root.join("node_modules/pkg/ignored.md"), "Should never be indexed").unwrap();

    // Outside-sandbox file
    let outside_dir = TempDir::new().unwrap();
    let outside_file = outside_dir.path().join("secret.txt");
    fs::write(&outside_file, "top secret").unwrap();

    let db = Database::open_in_memory().unwrap();
    let folder = db
        .add_folder(&root.to_string_lossy(), &default_exclude_patterns())
        .unwrap();

    // Verify sandbox enforcement
    let roots = db.list_folders().unwrap();
    assert!(ensure_within_roots(&root.join("novelova_spec.md"), &roots).is_ok());
    assert!(ensure_within_roots(&outside_file, &roots).is_err());

    // Enqueue scan + test pause/resume
    db.enqueue_job("scan_folder", Some(folder.id)).unwrap();
    let runner = JobRunner::new(db.clone()).unwrap();

    runner.pause();
    assert!(!runner.process_one_job().unwrap(), "Paused runner must not process jobs");
    assert_eq!(runner.status().unwrap().state, "paused");

    runner.resume();
    let processed = runner.drain_all().unwrap();
    assert!(processed >= 9, "Expected scan + extraction jobs to run, got {processed}");

    // Verify exclusion worked
    let all_files = db.list_files(Some(folder.id), None, 100, 0).unwrap();
    assert_eq!(all_files.len(), 9, "node_modules file must be excluded");

    // Verify corrupt PDF surfaced as explicit error
    let errors = db.list_error_files(10).unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].filename, "corrupt.pdf");
    assert!(errors[0].error_message.is_some());

    // Verify PNG is metadata_only yet searchable by filename
    let png_hits = search_local_fts5(&db, "diagram_preview", &SearchFilters::default()).unwrap();
    assert_eq!(png_hits.len(), 1);
    assert_eq!(png_hits[0].file.index_status, "metadata_only");

    // Verify FTS5 full-text search across every supported format
    let md_hits = search_local_fts5(&db, "resumable audiobook", &SearchFilters::default()).unwrap();
    assert_eq!(md_hits.len(), 1);
    assert_eq!(md_hits[0].file.filename, "novelova_spec.md");
    assert!(md_hits[0].excerpt.contains("[[resumable]]"));

    let docx_hits = search_local_fts5(&db, "polling Server Sent", &SearchFilters::default()).unwrap();
    assert_eq!(docx_hits.len(), 1);
    assert_eq!(docx_hits[0].file.filename, "architecture_notes.docx");

    let pptx_hits = search_local_fts5(&db, "Indexing Milestone", &SearchFilters::default()).unwrap();
    assert_eq!(pptx_hits.len(), 1);
    assert_eq!(pptx_hits[0].file.filename, "roadmap_deck.pptx");

    let xlsx_hits = search_local_fts5(&db, "Qwen3BatchOptimization", &SearchFilters::default()).unwrap();
    assert_eq!(xlsx_hits.len(), 1);
    assert_eq!(xlsx_hits[0].file.filename, "tts_benchmarks.xlsx");

    let pdf_hits = search_local_fts5(&db, "ResumableSynthesisPipeline", &SearchFilters::default()).unwrap();
    assert_eq!(pdf_hits.len(), 1);
    assert_eq!(pdf_hits[0].file.filename, "thesis_proposal.pdf");

    let json_hits = search_local_fts5(&db, "sqlite_fts5_local", &SearchFilters::default()).unwrap();
    assert_eq!(json_hits.len(), 1);
    assert_eq!(json_hits[0].file.filename, "config.json");

    let csv_hits = search_local_fts5(&db, "Qwen3", &SearchFilters {
        extension: Some("csv".to_string()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(csv_hits.len(), 1);
    assert_eq!(csv_hits[0].file.filename, "metrics.csv");

    // Verify file details preview chunks
    let details = get_file_details(&db, md_hits[0].file.id).unwrap().unwrap();
    assert!(!details.preview_chunks.is_empty());

    // Verify idempotency: rescanning unchanged folder enqueues 0 new extractions (only corrupt error retries)
    let rescan = scan_folder(&db, &folder).unwrap();
    assert_eq!(rescan.discovered, 9);
    assert_eq!(
        rescan.enqueued_extract, 1,
        "Only the previously errored corrupt.pdf should re-enqueue; 8 unchanged files must be skipped"
    );
}
