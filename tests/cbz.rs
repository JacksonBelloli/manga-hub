use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::services::storage::cbz::{CbzBuildRequest, CbzBuilder, CbzError, ComicInfo};
use laravel::testing::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;
use zip::{CompressionMethod, ZipArchive};

static CBZ_TEST_COUNTER: AtomicUsize = AtomicUsize::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique_dir(label: &str) -> PathBuf {
    let seq = CBZ_TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("mangahub-cbz-{label}-{}-{seq}", std::process::id()))
}

fn jpeg_bytes() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0xFF, 0xD9,
    ]
}

fn png_bytes() -> Vec<u8> {
    vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01,
    ]
}

fn webp_bytes() -> Vec<u8> {
    b"RIFF\x24\x00\x00\x00WEBPVP8 \x18\x00\x00\x00".to_vec()
}

#[laravel::test]
async fn cbz_builder_creates_valid_stored_archive_with_ordered_pages_and_comic_info(
    _app: Application,
) -> laravel::Result<()> {
    let dir = unique_dir("valid");
    let _guard = TempDirGuard(dir.clone());
    tokio::fs::create_dir_all(&dir).await?;

    let p1 = dir.join("page_a.jpg");
    let p2 = dir.join("page_b.png");
    let p3 = dir.join("page_c.webp");
    tokio::fs::write(&p1, jpeg_bytes()).await?;
    tokio::fs::write(&p2, png_bytes()).await?;
    tokio::fs::write(&p3, webp_bytes()).await?;

    let output_path = dir.join("nested/chapters/chapter-12.cbz");

    let result = CbzBuilder::build(CbzBuildRequest {
        pages: vec![p1, p2, p3],
        output_path: output_path.clone(),
        comic_info: ComicInfo {
            series: "Vagabond".to_owned(),
            title: "Chapter 12.5: Musashi".to_owned(),
            chapter_number: Some(12.5),
            summary: Some("A samurai journey.".to_owned()),
            writer: Some("Takehiko Inoue".to_owned()),
            penciller: Some("Takehiko Inoue".to_owned()),
            genres: vec!["Action".to_owned(), "Seinen".to_owned()],
            web: Some("https://example.com/manga/vagabond".to_owned()),
            language_iso: Some("en".to_owned()),
            scanlator: Some("Scan Group".to_owned()),
            page_count: 0,
        },
    })
    .await?;

    assert_eq!(result.path, output_path);
    assert_eq!(result.page_count, 3);
    assert!(result.size_bytes > 0);
    assert!(output_path.exists());
    assert!(!output_path.with_file_name("chapter-12.cbz.tmp").exists());

    let mut archive = ZipArchive::new(File::open(&output_path)?)?;
    assert_eq!(archive.len(), 4);

    let expected_files: [(&str, Vec<u8>); 3] = [
        ("0001.jpg", jpeg_bytes()),
        ("0002.png", png_bytes()),
        ("0003.webp", webp_bytes()),
    ];

    for (idx, (expected_name, expected_bytes)) in expected_files.iter().enumerate() {
        let mut entry = archive.by_index(idx)?;
        assert_eq!(entry.name()?.as_ref(), *expected_name);
        assert_eq!(entry.compression(), CompressionMethod::Stored);

        let mut actual = Vec::new();
        entry.read_to_end(&mut actual)?;
        assert_eq!(&actual, expected_bytes);
    }

    let mut xml_entry = archive.by_index(3)?;
    assert_eq!(xml_entry.name()?.as_ref(), "ComicInfo.xml");
    assert_eq!(xml_entry.compression(), CompressionMethod::Stored);

    let mut xml = String::new();
    xml_entry.read_to_string(&mut xml)?;
    assert!(xml.contains("<Series>Vagabond</Series>"));
    assert!(xml.contains("<Title>Chapter 12.5: Musashi</Title>"));
    assert!(xml.contains("<Number>12.5</Number>"));
    assert!(xml.contains("<Writer>Takehiko Inoue</Writer>"));
    assert!(xml.contains("<Penciller>Takehiko Inoue</Penciller>"));
    assert!(xml.contains("<Genre>Action, Seinen</Genre>"));
    assert!(xml.contains("<LanguageISO>en</LanguageISO>"));
    assert!(xml.contains("<ScanInformation>Scan Group</ScanInformation>"));
    assert!(xml.contains("<PageCount>3</PageCount>"));
    assert!(xml.contains("<Manga>YesAndRightToLeft</Manga>"));

    Ok(())
}

#[laravel::test]
fn comic_info_xml_escapes_special_characters_and_formats_integer_numbers() -> laravel::Result<()> {
    let xml = CbzBuilder::render_comic_info_xml(&ComicInfo {
        series: "Berserk & <Dark> \"Fantasia\"".to_owned(),
        title: "Capítulo 42 — O Eclipse".to_owned(),
        chapter_number: Some(42.0),
        summary: Some("A < B & C > D".to_owned()),
        writer: Some("Kentaro Miura".to_owned()),
        penciller: None,
        genres: vec!["Dark Fantasy".to_owned(), "  ".to_owned()],
        web: None,
        language_iso: Some("pt-BR".to_owned()),
        scanlator: None,
        page_count: 18,
    })?;

    assert!(xml.contains("<Number>42</Number>"));
    assert!(xml.contains("Berserk &amp; &lt;Dark&gt;"));
    assert!(xml.contains("<Genre>Dark Fantasy</Genre>"));
    assert!(!xml.contains("<Penciller>"));

    // Verify quick-xml parses the generated document cleanly without errors
    let mut reader = Reader::from_str(&xml);
    let mut saw_root = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) if event.name().as_ref() == "ComicInfo" => saw_root = true,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("Generated ComicInfo.xml was not valid XML: {error}"),
        }
    }
    assert!(saw_root);

    Ok(())
}

#[laravel::test]
async fn cbz_builder_rejects_invalid_inputs_and_cleans_up_temp_files(
    _app: Application,
) -> laravel::Result<()> {
    let dir = unique_dir("errors");
    let _guard = TempDirGuard(dir.clone());
    tokio::fs::create_dir_all(&dir).await?;

    let base_info = ComicInfo {
        series: "Test".to_owned(),
        title: "Ch 1".to_owned(),
        chapter_number: Some(1.0),
        summary: None,
        writer: None,
        penciller: None,
        genres: Vec::new(),
        web: None,
        language_iso: None,
        scanlator: None,
        page_count: 0,
    };

    let empty_out = dir.join("empty.cbz");
    let empty_res = CbzBuilder::build(CbzBuildRequest {
        pages: Vec::new(),
        output_path: empty_out.clone(),
        comic_info: base_info.clone(),
    })
    .await;
    assert!(matches!(empty_res, Err(CbzError::NoPages)));
    assert!(!empty_out.exists());

    let bad_ext_file = dir.join("0001.html");
    tokio::fs::write(&bad_ext_file, b"<html>bad</html>").await?;
    let bad_ext_out = dir.join("bad-ext.cbz");
    let bad_ext_res = CbzBuilder::build(CbzBuildRequest {
        pages: vec![bad_ext_file],
        output_path: bad_ext_out.clone(),
        comic_info: base_info.clone(),
    })
    .await;
    assert!(matches!(
        bad_ext_res,
        Err(CbzError::UnsupportedPageExtension(_))
    ));
    assert!(!bad_ext_out.exists());

    // Missing file fails mid-stream and leaves no .cbz or .cbz.tmp behind
    let missing_out = dir.join("missing.cbz");
    let missing_res = CbzBuilder::build(CbzBuildRequest {
        pages: vec![dir.join("does-not-exist.jpg")],
        output_path: missing_out.clone(),
        comic_info: base_info,
    })
    .await;
    assert!(missing_res.is_err());
    assert!(!missing_out.exists());
    assert!(!dir.join("missing.cbz.tmp").exists());

    Ok(())
}

#[laravel::test]
async fn cbz_builder_atomically_replaces_existing_archive(
    _app: Application,
) -> laravel::Result<()> {
    let dir = unique_dir("replace");
    let _guard = TempDirGuard(dir.clone());
    tokio::fs::create_dir_all(&dir).await?;

    let p1 = dir.join("0001.jpg");
    let p2 = dir.join("0002.png");
    tokio::fs::write(&p1, jpeg_bytes()).await?;
    tokio::fs::write(&p2, png_bytes()).await?;

    let output_path = dir.join("chapter-1.cbz");
    let info = ComicInfo {
        series: "Vinland Saga".to_owned(),
        title: "Chapter 1".to_owned(),
        chapter_number: Some(1.0),
        summary: None,
        writer: Some("Makoto Yukimura".to_owned()),
        penciller: None,
        genres: Vec::new(),
        web: None,
        language_iso: Some("en".to_owned()),
        scanlator: None,
        page_count: 1,
    };

    CbzBuilder::build(CbzBuildRequest {
        pages: vec![p1.clone()],
        output_path: output_path.clone(),
        comic_info: info.clone(),
    })
    .await?;

    let updated = CbzBuilder::build(CbzBuildRequest {
        pages: vec![p1, p2],
        output_path: output_path.clone(),
        comic_info: info,
    })
    .await?;

    assert_eq!(updated.page_count, 2);
    assert!(!dir.join("chapter-1.cbz.tmp").exists());

    let archive = ZipArchive::new(File::open(&output_path)?)?;
    assert_eq!(archive.len(), 3);

    Ok(())
}
