use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::jobs::DownloadChapterJob;
use app::models::{Chapter, ChapterDownload, DownloadStatus, LibraryEntry, Manga, Source, User};
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteMangaStatus, RemoteSource, SearchPage, SourceSearchQuery,
};
use app::services::downloads::DownloadManager;
use app::services::storage::image_validator::{
    ImageFormat, ImageValidationError, detect_image_format, validate_image_file,
};
use async_trait::async_trait;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue;
use laravel::testing::prelude::*;

static STORAGE_COUNTER: AtomicUsize = AtomicUsize::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique_test_storage_dir(label: &str) -> PathBuf {
    let seq = STORAGE_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "mangahub-test-{label}-{}-{seq}",
        std::process::id()
    ))
}

fn app_with_isolated_storage() -> Application {
    let dir = unique_test_storage_dir("downloads");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_DOWNLOAD_MAX_RETRIES", "2")
        .create()
}

fn app_with_tiny_storage_quota() -> Application {
    let dir = unique_test_storage_dir("quota");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_MAX_STORAGE_MB", "1")
        .create()
}

fn sample_jpeg() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9,
    ]
}

fn sample_png() -> Vec<u8> {
    vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01,
    ]
}

enum StubMode {
    ValidWithTransientRetry,
    InvalidHtmlOnSecondPage,
}

struct DownloadStubProvider {
    mode: StubMode,
    page1_attempts: AtomicUsize,
}

impl DownloadStubProvider {
    fn valid_with_retry() -> Self {
        Self {
            mode: StubMode::ValidWithTransientRetry,
            page1_attempts: AtomicUsize::new(0),
        }
    }

    fn invalid_html_page() -> Self {
        Self {
            mode: StubMode::InvalidHtmlOnSecondPage,
            page1_attempts: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl CatalogProvider for DownloadStubProvider {
    fn provider_id(&self) -> &'static str {
        "suwayomi"
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        Ok(ProviderHealth {
            provider: "suwayomi".to_owned(),
            reachable: true,
            version: Some("v2.4.2373".to_owned()),
            build_type: Some("Stable".to_owned()),
        })
    }

    async fn list_extensions(&self) -> Result<Vec<RemoteExtension>, CatalogError> {
        Ok(Vec::new())
    }

    async fn list_sources(&self) -> Result<Vec<RemoteSource>, CatalogError> {
        Ok(Vec::new())
    }

    async fn search_source(&self, query: &SourceSearchQuery) -> Result<SearchPage, CatalogError> {
        Ok(SearchPage {
            items: Vec::new(),
            page: query.page,
            has_next_page: false,
        })
    }

    async fn search_sources(
        &self,
        _source_external_ids: &[String],
        _query: &str,
        _page: u32,
    ) -> MultiSourceSearchResult {
        MultiSourceSearchResult::default()
    }

    async fn get_manga(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<RemoteMangaDetails, CatalogError> {
        if reference.remote_id != "42" {
            return Err(CatalogError::NotFound {
                provider: "suwayomi",
                resource: reference.remote_id.clone(),
            });
        }

        Ok(RemoteMangaDetails {
            provider: "suwayomi".to_owned(),
            source_external_id: "src-100".to_owned(),
            source_name: Some("MangaDex (EN)".to_owned()),
            remote_id: "42".to_owned(),
            external_id: "/manga/vagabond".to_owned(),
            title: "Vagabond".to_owned(),
            author: Some("Takehiko Inoue".to_owned()),
            artist: None,
            description: None,
            genres: vec!["Action".to_owned()],
            status: RemoteMangaStatus::Hiatus,
            source_url: None,
            cover_key: Some("42".to_owned()),
        })
    }

    async fn list_chapters(
        &self,
        _reference: &RemoteMangaRef,
    ) -> Result<Vec<RemoteChapter>, CatalogError> {
        Ok(vec![
            RemoteChapter {
                remote_id: "302".to_owned(),
                external_id: "/ch/302".to_owned(),
                name: "Chapter 302".to_owned(),
                chapter_number: Some(302.0),
                scanlator: Some("Scan A".to_owned()),
                uploaded_at_ms: Some(1_700_000_000_000),
                source_order: 2,
                page_count: Some(2),
            },
            RemoteChapter {
                remote_id: "301".to_owned(),
                external_id: "/ch/301".to_owned(),
                name: "Chapter 301".to_owned(),
                chapter_number: Some(301.0),
                scanlator: None,
                uploaded_at_ms: Some(1_699_000_000_000),
                source_order: 1,
                page_count: Some(2),
            },
        ])
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
        if manga_ref.remote_id != "42" || (chapter_remote_id != "301" && chapter_remote_id != "302")
        {
            return Err(CatalogError::NotFound {
                provider: "suwayomi",
                resource: format!("manga/{}/chapter/{chapter_remote_id}", manga_ref.remote_id),
            });
        }

        Ok(RemoteChapterPages {
            provider: "suwayomi".to_owned(),
            source_external_id: "src-100".to_owned(),
            manga_remote_id: "42".to_owned(),
            chapter: RemoteChapter {
                remote_id: chapter_remote_id.to_owned(),
                external_id: format!("/ch/{chapter_remote_id}"),
                name: format!("Chapter {chapter_remote_id}"),
                chapter_number: chapter_remote_id.parse::<f64>().ok(),
                scanlator: None,
                uploaded_at_ms: None,
                source_order: 1,
                page_count: Some(2),
            },
            page_paths: vec![
                format!("/api/v1/manga/42/chapter/{chapter_remote_id}/page/0"),
                format!("/api/v1/manga/42/chapter/{chapter_remote_id}/page/1"),
            ],
        })
    }

    async fn fetch_page_image(&self, page_path: &str) -> Result<CoverStream, CatalogError> {
        if page_path.ends_with("/page/0") {
            return Ok(CoverStream::Bytes {
                content_type: "image/jpeg".to_owned(),
                bytes: sample_jpeg(),
            });
        }

        if page_path.ends_with("/page/1") {
            return match self.mode {
                StubMode::ValidWithTransientRetry => {
                    let attempt = self.page1_attempts.fetch_add(1, Ordering::SeqCst);
                    if attempt == 0 {
                        Err(CatalogError::Unavailable {
                            provider: "suwayomi",
                            message: "transient network error".to_owned(),
                        })
                    } else {
                        Ok(CoverStream::Bytes {
                            content_type: "image/png".to_owned(),
                            bytes: sample_png(),
                        })
                    }
                }
                StubMode::InvalidHtmlOnSecondPage => Ok(CoverStream::Bytes {
                    content_type: "text/html".to_owned(),
                    bytes: b"<!DOCTYPE html><html><body>Cloudflare error</body></html>".to_vec(),
                }),
            };
        }

        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: page_path.to_owned(),
        })
    }

    async fn fetch_cover(&self, _reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/jpeg".to_owned(),
            bytes: sample_jpeg(),
        })
    }
}

#[laravel::test]
async fn image_validator_accepts_known_formats_and_rejects_invalid_payloads() -> laravel::Result<()>
{
    assert_eq!(detect_image_format(&sample_jpeg()), Some(ImageFormat::Jpeg));
    assert_eq!(detect_image_format(&sample_png()), Some(ImageFormat::Png));
    assert_eq!(
        detect_image_format(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
        Some(ImageFormat::Webp)
    );
    assert_eq!(
        detect_image_format(b"GIF89a\x01\x00\x01\x00\x00\x00"),
        Some(ImageFormat::Gif)
    );
    assert_eq!(
        detect_image_format(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"),
        Some(ImageFormat::Avif)
    );
    assert_eq!(detect_image_format(b"<html>not an image</html>"), None);

    let dir = unique_test_storage_dir("validator");
    let _guard = TempDirGuard(dir.clone());
    tokio::fs::create_dir_all(&dir).await?;

    let jpg_path = dir.join("valid.part");
    tokio::fs::write(&jpg_path, sample_jpeg()).await?;
    let (format, size) = validate_image_file(&jpg_path).await?;
    assert_eq!(format, ImageFormat::Jpeg);
    assert_eq!(size, sample_jpeg().len() as u64);

    let tiny_path = dir.join("tiny.part");
    tokio::fs::write(&tiny_path, b"\xFF\xD8\xFF").await?;
    assert!(matches!(
        validate_image_file(&tiny_path).await,
        Err(ImageValidationError::TooSmall { .. })
    ));

    let html_path = dir.join("html.part");
    tokio::fs::write(&html_path, b"<html><body>403 Forbidden</body></html>").await?;
    assert!(matches!(
        validate_image_file(&html_path).await,
        Err(ImageValidationError::UnsupportedFormat)
    ));

    Ok(())
}

#[laravel::test]
async fn guests_cannot_access_download_endpoints(app: Application) {
    app.get("/downloads").await.assert_redirect_to("/login");

    app.post("/downloads")
        .json(json!({
            "manga_remote_id": "42",
            "chapter_remote_ids": ["301"],
        }))
        .await
        .assert_unauthorized();

    app.post("/downloads/1/cancel")
        .await
        .assert_redirect_to("/login");

    app.post("/downloads/1/retry")
        .await
        .assert_redirect_to("/login");

    app.delete("/downloads/1")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test(app = app_with_isolated_storage)]
async fn enqueueing_chapters_creates_records_dispatches_jobs_and_deduplicates(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let queue = queue::fake();
    app.swap_as(Arc::new(DownloadStubProvider::valid_with_retry()) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;

    app.post("/downloads")
        .acting_as(&user)
        .from("/mangas/42")
        .json(json!({
            "manga_remote_id": "42",
            "chapter_remote_ids": ["301", "302", "301"],
        }))
        .await
        .assert_redirect_to("/mangas/42");

    queue.assert_pushed_times::<DownloadChapterJob>(2);
    queue.assert_pushed_where::<DownloadChapterJob>(|job| job.queue() == "downloads");

    let downloads = ChapterDownload::query().get().await?;
    assert_eq!(downloads.len(), 2);
    assert!(
        downloads
            .iter()
            .all(|item| item.status == DownloadStatus::Pending)
    );

    // Re-requesting an active download must not enqueue a duplicate job
    app.post("/downloads")
        .acting_as(&user)
        .from("/mangas/42")
        .json(json!({
            "manga_remote_id": "42",
            "chapter_remote_ids": ["301"],
        }))
        .await
        .assert_redirect_to("/mangas/42");

    queue.assert_pushed_times::<DownloadChapterJob>(2);

    // Marking chapter 302 as completed prevents re-enqueueing it
    let ch302 = Chapter::first_where(Chapter::remote_id.eq("302"))
        .await?
        .expect("chapter 302 should exist");
    let mut dl302 = ChapterDownload::first_where(ChapterDownload::chapter_id.eq(ch302.id))
        .await?
        .expect("download for 302 should exist");
    update!(dl302 {
        status: DownloadStatus::Completed,
        total_pages: 2,
        downloaded_pages: 2,
        file_size_bytes: Some(1024),
        completed_at: Some(laravel::now()),
    })
    .await?;

    app.post("/downloads")
        .acting_as(&user)
        .from("/mangas/42")
        .json(json!({
            "manga_remote_id": "42",
            "chapter_remote_ids": ["302"],
        }))
        .await
        .assert_redirect_to("/mangas/42");

    queue.assert_pushed_times::<DownloadChapterJob>(2);

    // Manga details page exposes chapterDownloads keyed by chapter external_id
    app.get("/mangas/42")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Mangas/Show")
        .equals("chapterDownloads./ch/301.status", "pending")
        .equals("chapterDownloads./ch/302.status", "completed");

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn shared_downloads_authorize_users_with_manga_in_library_and_hide_from_others(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let queue = queue::fake();

    let requester = User::factory().create().await?;
    let library_peer = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let source = Source::factory().create().await?;
    let manga = Manga::factory().for_(Manga::source, &source).create().await?;
    let chapter = Chapter::factory()
        .for_(Chapter::manga, &manga)
        .create()
        .await?;

    create!(LibraryEntry {
        user: &library_peer,
        manga: &manga,
    })
    .await?;

    let download = create!(ChapterDownload {
        requested_by_user_id: Some(requester.id),
        chapter: &chapter,
        status: DownloadStatus::Pending,
        total_pages: 10,
        downloaded_pages: 0,
    })
    .await?;

    // Peer who has the manga in their library can view the shared download
    app.get("/downloads")
        .acting_as(&library_peer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Downloads/Index")
        .equals("counts.all", 1)
        .equals("counts.active", 1)
        .equals("downloads.0.id", download.id);

    // Outsider without the manga in their library does not see or manage it
    app.get("/downloads")
        .acting_as(&outsider)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Downloads/Index")
        .equals("counts.all", 0);

    app.post(&format!("/downloads/{}/cancel", download.id))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    app.delete(&format!("/downloads/{}", download.id))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    // Library peer can cancel and then retry the shared download
    app.post(&format!("/downloads/{}/cancel", download.id))
        .acting_as(&library_peer)
        .from("/downloads")
        .await
        .assert_redirect_to("/downloads");

    let cancelled = ChapterDownload::find_or_fail(download.id).await?;
    assert_eq!(cancelled.status, DownloadStatus::Cancelled);

    app.post(&format!("/downloads/{}/retry", download.id))
        .acting_as(&library_peer)
        .from("/downloads")
        .await
        .assert_redirect_to("/downloads");

    let retried = ChapterDownload::find_or_fail(download.id).await?;
    assert_eq!(retried.status, DownloadStatus::Pending);
    queue.assert_pushed_times::<DownloadChapterJob>(1);

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn download_chapter_job_streams_validates_pages_stores_artifact_and_cleans_up(
    app: Application,
) -> laravel::Result<()> {
    let storage_root = DownloadManager::storage_root();
    let _storage_guard = TempDirGuard(storage_root.clone());

    let stub = Arc::new(DownloadStubProvider::valid_with_retry());
    app.swap_as(Arc::clone(&stub) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-100",
        name: "MangaDex (EN)",
        lang: "en",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/vagabond",
        remote_id: Some("42".to_owned()),
        title: "Vagabond",
    })
    .await?;
    let chapter = create!(Chapter {
        manga: &manga,
        external_id: "/ch/302",
        remote_id: Some("302".to_owned()),
        name: "Chapter 302",
        chapter_number: Some(302.0),
        source_order: 2,
    })
    .await?;
    let download = create!(ChapterDownload {
        requested_by_user_id: Some(user.id),
        chapter: &chapter,
        status: DownloadStatus::Pending,
    })
    .await?;

    app.job(DownloadChapterJob {
        download_id: download.id,
    })
    .await
    .assert_succeeded();

    // Second page failed once transiently and succeeded on retry
    assert_eq!(stub.page1_attempts.load(Ordering::SeqCst), 2);

    let completed = ChapterDownload::find_or_fail(download.id).await?;
    let expected_relative = format!("{}/chapters/chapter-{}.cbz", manga.id, chapter.id);
    let cbz_path = storage_root.join(&expected_relative);
    let cbz_metadata = tokio::fs::metadata(&cbz_path).await?;

    assert_eq!(completed.status, DownloadStatus::Completed);
    assert_eq!(completed.total_pages, 2);
    assert_eq!(completed.downloaded_pages, 2);
    assert_eq!(completed.attempts, 1);
    assert_eq!(completed.file_size_bytes, Some(cbz_metadata.len() as i64));
    assert_eq!(completed.storage_path.as_deref(), Some(expected_relative.as_str()));
    assert!(completed.completed_at.is_some());
    assert!(completed.error_message.is_none());

    // Final stored CBZ contains ordered stored images and ComicInfo.xml
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&cbz_path)?)?;
    assert_eq!(archive.len(), 3);
    {
        use std::io::Read;
        {
            let mut page1 = archive.by_index(0)?;
            assert_eq!(page1.name()?.as_ref(), "0001.jpg");
            assert_eq!(page1.compression(), zip::CompressionMethod::Stored);
            let mut bytes1 = Vec::new();
            page1.read_to_end(&mut bytes1)?;
            assert_eq!(bytes1, sample_jpeg());
        }
        {
            let mut page2 = archive.by_index(1)?;
            assert_eq!(page2.name()?.as_ref(), "0002.png");
            assert_eq!(page2.compression(), zip::CompressionMethod::Stored);
            let mut bytes2 = Vec::new();
            page2.read_to_end(&mut bytes2)?;
            assert_eq!(bytes2, sample_png());
        }
        {
            let mut meta = archive.by_index(2)?;
            assert_eq!(meta.name()?.as_ref(), "ComicInfo.xml");
            let mut xml = String::new();
            meta.read_to_string(&mut xml)?;
            assert!(xml.contains("<Series>Vagabond</Series>"));
            assert!(xml.contains("<Title>Chapter 302</Title>"));
            assert!(xml.contains("<Number>302</Number>"));
            assert!(xml.contains("<PageCount>2</PageCount>"));
        }
    }

    // Temporary directory was cleaned up after CBZ validation
    assert!(!DownloadManager::temp_dir_for(download.id).exists());
    assert!(!cbz_path.with_file_name(format!("chapter-{}.cbz.tmp", chapter.id)).exists());

    // Deleting the download removes both database record and CBZ file on disk
    app.delete(&format!("/downloads/{}", download.id))
        .acting_as(&user)
        .from("/downloads")
        .await
        .assert_redirect_to("/downloads");

    app.assert_model_missing(&completed).await;
    assert!(!cbz_path.exists());

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn download_chapter_job_marks_failed_on_invalid_image_and_cleans_temp_dir(
    app: Application,
) -> laravel::Result<()> {
    let storage_root = DownloadManager::storage_root();
    let _storage_guard = TempDirGuard(storage_root);

    app.swap_as(Arc::new(DownloadStubProvider::invalid_html_page()) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-100",
        name: "MangaDex (EN)",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/vagabond",
        remote_id: Some("42".to_owned()),
        title: "Vagabond",
    })
    .await?;
    let chapter = create!(Chapter {
        manga: &manga,
        external_id: "/ch/301",
        remote_id: Some("301".to_owned()),
        name: "Chapter 301",
        source_order: 1,
    })
    .await?;
    let download = create!(ChapterDownload {
        requested_by_user_id: Some(user.id),
        chapter: &chapter,
        status: DownloadStatus::Pending,
    })
    .await?;

    app.job(DownloadChapterJob {
        download_id: download.id,
    })
    .await
    .assert_succeeded();

    let failed = ChapterDownload::find_or_fail(download.id).await?;
    assert_eq!(failed.status, DownloadStatus::Failed);
    assert!(failed.error_message.is_some());
    assert!(failed.storage_path.is_none());
    assert!(!DownloadManager::temp_dir_for(download.id).exists());

    Ok(())
}

#[laravel::test(app = app_with_tiny_storage_quota)]
async fn storage_quota_blocks_new_downloads_when_limit_is_reached(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let _queue = queue::fake();
    app.swap_as(Arc::new(DownloadStubProvider::valid_with_retry()) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;
    let existing_chapter = Chapter::factory().create().await?;
    ChapterDownload::factory()
        .for_(ChapterDownload::chapter, &existing_chapter)
        .completed("1/chapters/chapter-1", 2 * 1024 * 1024, 20)
        .create()
        .await?;

    app.post("/downloads")
        .acting_as(&user)
        .json(json!({
            "manga_remote_id": "42",
            "chapter_remote_ids": ["301"],
        }))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn stale_download_recovery_marks_stuck_downloads_failed_and_cleans_orphan_dirs(
    app: Application,
) -> laravel::Result<()> {
    let storage_root = DownloadManager::storage_root();
    let _storage_guard = TempDirGuard(storage_root.clone());

    let stuck_chapter = Chapter::factory().create().await?;
    let active_chapter = Chapter::factory().create().await?;

    let stuck = create!(ChapterDownload {
        chapter: &stuck_chapter,
        status: DownloadStatus::Downloading,
        total_pages: 10,
        downloaded_pages: 3,
    })
    .await?;

    // Backdate `updated_at` past the 15-minute stale threshold
    let old_ts = laravel::now() - 30.minutes();
    ChapterDownload::query()
        .filter(ChapterDownload::id.eq(stuck.id))
        .update_values(laravel::db::values! { updated_at: old_ts })
        .await?;

    let active = create!(ChapterDownload {
        chapter: &active_chapter,
        status: DownloadStatus::Downloading,
        total_pages: 10,
        downloaded_pages: 1,
    })
    .await?;

    let stuck_tmp = DownloadManager::temp_dir_for(stuck.id);
    let active_tmp = DownloadManager::temp_dir_for(active.id);
    let orphan_tmp = DownloadManager::temp_dir_for(999_999);

    tokio::fs::create_dir_all(&stuck_tmp).await?;
    tokio::fs::create_dir_all(&active_tmp).await?;
    tokio::fs::create_dir_all(&orphan_tmp).await?;

    let summary = DownloadManager::recover_stale_downloads().await?;

    assert_eq!(summary.recovered_downloads, 1);
    assert!(summary.cleaned_temp_dirs >= 1);

    let reloaded_stuck = ChapterDownload::find_or_fail(stuck.id).await?;
    assert_eq!(reloaded_stuck.status, DownloadStatus::Failed);
    assert!(reloaded_stuck.error_message.is_some());

    let reloaded_active = ChapterDownload::find_or_fail(active.id).await?;
    assert_eq!(reloaded_active.status, DownloadStatus::Downloading);

    assert!(!stuck_tmp.exists());
    assert!(!orphan_tmp.exists());
    assert!(active_tmp.exists());

    // Reference `app` so it stays alive until after the assertions
    let _ = &app;
    Ok(())
}
