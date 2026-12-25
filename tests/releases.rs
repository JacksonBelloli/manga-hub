use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use app::jobs::{CheckLibraryUpdatesJob, RefreshMangaChaptersJob};
use app::models::{
    Chapter, ChapterDownload, DownloadStatus, LibraryEntry, Manga, MangaUpdateState,
    OpdsCredential, Source, User, UserChapterDownload,
};
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteSource, SearchPage, SourceSearchQuery,
};
use app::services::downloads::DownloadManager;
use app::services::releases::{
    AcquisitionHistory, BaselineAction, DiscoveryService, ReleasesQuery, TrackingService,
};
use app::services::storage::cbz::{CbzBuildRequest, CbzBuilder, ComicInfo};
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;

static RELEASES_STORAGE_COUNTER: AtomicUsize = AtomicUsize::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique_releases_storage(label: &str) -> PathBuf {
    let seq = RELEASES_STORAGE_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "mangahub-releases-{label}-{}-{seq}",
        std::process::id()
    ))
}

fn app_with_isolated_storage() -> Application {
    let dir = unique_releases_storage("storage");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_OPDS_ON_DEMAND_WAIT_SECONDS", "0")
        .create()
}

fn app_with_small_opds_pages() -> Application {
    let dir = unique_releases_storage("opds-pages");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_OPDS_PAGE_SIZE", "5")
        .with_env("MANGAHUB_OPDS_ON_DEMAND_WAIT_SECONDS", "0")
        .create()
}

fn basic_auth_header(username: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{username}:{password}")))
}

fn sample_jpeg() -> Vec<u8> {
    let mut bytes = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01,
    ];
    bytes.extend_from_slice(&vec![0xAA; 2048]);
    bytes.extend_from_slice(&[0xFF, 0xD9]);
    bytes
}

fn assert_valid_atom_xml(xml: &str) {
    let mut reader = Reader::from_str(xml);
    let mut saw_feed = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) if event.name().as_ref() == "feed" => saw_feed = true,
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("OPDS XML was not well-formed: {error}\n{xml}"),
        }
    }
    assert!(saw_feed, "Expected <feed> root element in OPDS XML");
}

async fn create_opds_user(email: &str, username: &str, password: &str) -> laravel::Result<User> {
    let user = create!(User::factory() {
        email: email,
        name: username,
    })
    .await?;

    create!(OpdsCredential {
        user: &user,
        username: username.to_owned(),
        password_hash: password.to_owned(),
    })
    .await?;

    Ok(user)
}

async fn create_chapter_row(
    manga: &Manga,
    remote_id: &str,
    name: &str,
    chapter_number: Option<f64>,
    source_order: i64,
    scanlator: Option<&str>,
    is_available: bool,
) -> laravel::Result<Chapter> {
    let now = laravel::now();
    create!(Chapter {
        manga: manga,
        external_id: remote_id.to_owned(),
        remote_id: Some(remote_id.to_owned()),
        name: name.to_owned(),
        chapter_number,
        source_order,
        scanlator: scanlator.map(str::to_owned),
        page_count: Some(12),
        uploaded_at: Some(now.clone()),
        discovered_at: now,
        is_available,
    })
    .await
}

async fn create_ready_cbz(manga: &Manga, chapter: &Chapter) -> laravel::Result<(String, i64)> {
    let storage_root = DownloadManager::storage_root();
    let rel_path = format!("{}/chapters/chapter-{}.cbz", manga.id, chapter.id);
    let tmp_dir = storage_root.join(format!("tmp-img-{}-{}", manga.id, chapter.id));
    tokio::fs::create_dir_all(&tmp_dir).await?;
    let page_path = tmp_dir.join("0001.jpg");
    tokio::fs::write(&page_path, sample_jpeg()).await?;

    let built = CbzBuilder::build(CbzBuildRequest {
        pages: vec![page_path],
        output_path: storage_root.join(&rel_path),
        comic_info: ComicInfo {
            series: manga.title.clone(),
            title: chapter.name.clone(),
            chapter_number: chapter.chapter_number,
            summary: None,
            writer: manga.author.clone(),
            penciller: None,
            genres: Vec::new(),
            web: None,
            language_iso: Some("pt-BR".to_owned()),
            scanlator: chapter.scanlator.clone(),
            page_count: 1,
        },
    })
    .await?;

    Ok((rel_path, built.size_bytes as i64))
}

#[derive(Default)]
struct MockCatalogState {
    chapters_by_manga: HashMap<String, Vec<RemoteChapter>>,
    failing_mangas: HashMap<String, String>,
    fail_all: bool,
    list_chapters_calls: AtomicUsize,
    fetch_pages_calls: AtomicUsize,
}

struct MockCatalogProvider {
    state: Arc<Mutex<MockCatalogState>>,
}

impl MockCatalogProvider {
    fn new() -> (Self, Arc<Mutex<MockCatalogState>>) {
        let state = Arc::new(Mutex::new(MockCatalogState::default()));
        (
            Self {
                state: Arc::clone(&state),
            },
            state,
        )
    }
}

#[async_trait]
impl CatalogProvider for MockCatalogProvider {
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
        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: reference.remote_id.clone(),
        })
    }

    async fn list_chapters(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<Vec<RemoteChapter>, CatalogError> {
        let guard = self.state.lock().unwrap();
        guard.list_chapters_calls.fetch_add(1, Ordering::SeqCst);
        if guard.fail_all {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "Suwayomi offline".to_owned(),
            });
        }
        if let Some(msg) = guard.failing_mangas.get(&reference.remote_id) {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: msg.clone(),
            });
        }
        Ok(guard
            .chapters_by_manga
            .get(&reference.remote_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
        let guard = self.state.lock().unwrap();
        guard.fetch_pages_calls.fetch_add(1, Ordering::SeqCst);
        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: format!("{}/{chapter_remote_id}", manga_ref.remote_id),
        })
    }

    async fn fetch_page_image(&self, page_path: &str) -> Result<CoverStream, CatalogError> {
        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: page_path.to_owned(),
        })
    }

    async fn fetch_cover(&self, reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: reference.remote_id.clone(),
        })
    }
}

#[laravel::test(app = app_with_isolated_storage)]
async fn tracking_defaults_baseline_configuration_and_cross_user_isolation(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let owner = create!(User::factory() {
        email: "owner@example.com",
        name: "Owner",
    })
    .await?;
    let intruder = create!(User::factory() {
        email: "intruder@example.com",
        name: "Intruder",
    })
    .await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-1",
        name: "MangaDex",
        lang: "pt-BR",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/solo-leveling",
        remote_id: Some("100".to_owned()),
        title: "Solo Leveling",
    })
    .await?;

    let ch1 = create_chapter_row(&manga, "1001", "Capítulo 1", Some(1.0), 1, None, true).await?;
    let ch2 = create_chapter_row(&manga, "1002", "Capítulo 2", Some(2.0), 2, None, true).await?;
    let ch3 = create_chapter_row(&manga, "1003", "Capítulo 3", Some(3.0), 3, None, true).await?;

    let entry = create!(LibraryEntry {
        user: &owner,
        manga: &manga,
    })
    .await?;

    // Default tracking is enabled, and unconfigured manga must NOT expose old chapters as pending releases.
    assert!(entry.tracking_enabled);
    assert!(entry.tracking_initialized_at.is_none());
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.tracked_count, 1);
    assert_eq!(overview.unconfigured_count, 1);
    assert_eq!(overview.pending_chapters_count, 0);
    assert!(overview.groups.is_empty());

    // Configure baseline at chapter 1 -> chapters 2 and 3 become pending.
    let entry =
        TrackingService::configure_baseline(&owner, entry, BaselineAction::Chapter(ch1.id)).await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.unconfigured_count, 0);
    assert_eq!(overview.pending_chapters_count, 2);
    assert_eq!(
        overview.groups[0]
            .pending_chapters
            .iter()
            .map(|p| p.chapter.id)
            .collect::<Vec<_>>(),
        vec![ch2.id, ch3.id]
    );

    // Advance baseline to all_current -> 0 pending.
    let entry =
        TrackingService::configure_baseline(&owner, entry, BaselineAction::AllCurrent).await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.pending_chapters_count, 0);

    // Rewind baseline to from_beginning -> all 3 pending again.
    let entry =
        TrackingService::configure_baseline(&owner, entry, BaselineAction::FromBeginning).await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.pending_chapters_count, 3);

    // Disable tracking -> 0 pending, disabled_count = 1.
    let entry = TrackingService::set_enabled(entry, false).await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.disabled_count, 1);
    assert_eq!(overview.pending_chapters_count, 0);

    // Re-enable -> 3 pending again.
    let entry = TrackingService::set_enabled(entry, true).await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.pending_chapters_count, 3);

    // Intruder cannot patch owner's tracking or refresh/restore owner's manga.
    app.patch(&format!("/library/{}/tracking", entry.id))
        .acting_as(&intruder)
        .json(&serde_json::json!({ "tracking_enabled": false }))
        .await
        .assert_not_found();

    app.post(&format!("/releases/mangas/{}/refresh", manga.id))
        .acting_as(&intruder)
        .json(&serde_json::json!({}))
        .await
        .assert_not_found();

    app.post(&format!("/releases/chapters/{}/restore", ch2.id))
        .acting_as(&intruder)
        .json(&serde_json::json!({}))
        .await
        .assert_not_found();

    // Removing library entry removes it from releases overview.
    entry.delete().await?;
    let overview = ReleasesQuery::user_overview(owner.id).await?;
    assert_eq!(overview.total_library_count, 0);
    assert_eq!(overview.pending_chapters_count, 0);

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn release_algorithm_handles_out_of_order_fractional_special_duplicate_reordered_and_multiuser(
    _app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let user_a = create!(User::factory() {
        email: "usera@example.com",
        name: "User A",
    })
    .await?;
    let user_b = create!(User::factory() {
        email: "userb@example.com",
        name: "User B",
    })
    .await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-2",
        name: "MangaDex",
        lang: "pt-BR",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/one-piece",
        remote_id: Some("200".to_owned()),
        title: "One Piece",
    })
    .await?;

    let ch49 = create_chapter_row(&manga, "c49", "Cap. 49", Some(49.0), 1, Some("Scan A"), true).await?;
    let ch50 = create_chapter_row(&manga, "c50", "Cap. 50", Some(50.0), 2, Some("Scan A"), true).await?;
    let ch50_5 =
        create_chapter_row(&manga, "c50_5", "Cap. 50.5", Some(50.5), 3, Some("Scan A"), true).await?;
    let ch51 = create_chapter_row(&manga, "c51", "Cap. 51", Some(51.0), 4, Some("Scan A"), true).await?;
    let ch51_dup = create_chapter_row(
        &manga,
        "c51_b",
        "Cap. 51 (V2)",
        Some(51.0),
        5,
        Some("Scan B"),
        true,
    )
    .await?;
    let ch_extra =
        create_chapter_row(&manga, "cextra", "Omake Especial", None, 6, Some("Scan A"), true).await?;
    let ch52 = create_chapter_row(&manga, "c52", "Cap. 52", Some(52.0), 7, Some("Scan A"), true).await?;
    let _ch_unavail = create_chapter_row(
        &manga,
        "c53_dead",
        "Cap. 53 (Indisponível)",
        Some(53.0),
        8,
        None,
        false,
    )
    .await?;

    let entry_a = create!(LibraryEntry {
        user: &user_a,
        manga: &manga,
    })
    .await?;
    let entry_b = create!(LibraryEntry {
        user: &user_b,
        manga: &manga,
    })
    .await?;

    // User A sets baseline at 50; User B sets baseline at 51.
    let _entry_a =
        TrackingService::configure_baseline(&user_a, entry_a, BaselineAction::Chapter(ch50.id)).await?;
    let _entry_b =
        TrackingService::configure_baseline(&user_b, entry_b, BaselineAction::Chapter(ch51.id)).await?;

    // Out-of-order acquisition by User A: downloads Cap. 52 first.
    AcquisitionHistory::record_delivery(user_a.id, ch52.id, false).await?;

    let overview_a = ReleasesQuery::user_overview(user_a.id).await?;
    let ids_a: Vec<u64> = overview_a.groups[0]
        .pending_chapters
        .iter()
        .map(|p| p.chapter.id)
        .collect();
    assert_eq!(ids_a, vec![ch50_5.id, ch51.id, ch51_dup.id, ch_extra.id]);
    assert!(!ids_a.contains(&ch49.id));

    // User B is unaffected by User A's acquisition and has baseline 51.
    let overview_b = ReleasesQuery::user_overview(user_b.id).await?;
    let ids_b: Vec<u64> = overview_b.groups[0]
        .pending_chapters
        .iter()
        .map(|p| p.chapter.id)
        .collect();
    assert_eq!(ids_b, vec![ch51_dup.id, ch_extra.id, ch52.id]);

    // Source reorders chapters: baseline identity (ch50) and numeric comparison keep ch49 excluded.
    let mut ch50_reloaded = Chapter::find(ch50.id).await?.unwrap();
    update!(ch50_reloaded { source_order: 20 }).await?;
    let mut ch49_reloaded = Chapter::find(ch49.id).await?.unwrap();
    update!(ch49_reloaded { source_order: 25 }).await?;

    let overview_a_after_reorder = ReleasesQuery::user_overview(user_a.id).await?;
    let ids_after: Vec<u64> = overview_a_after_reorder.groups[0]
        .pending_chapters
        .iter()
        .map(|p| p.chapter.id)
        .collect();
    assert!(!ids_after.contains(&ch49.id));
    assert!(ids_after.contains(&ch50_5.id));

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn acquisition_history_tracks_completed_deliveries_only_and_is_per_user(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let user_a = create_opds_user("a@example.com", "user_a", "secret-a-123").await?;
    let user_b = create_opds_user("b@example.com", "user_b", "secret-b-123").await?;
    let intruder = create_opds_user("c@example.com", "intruder", "secret-c-123").await?;

    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-3",
        name: "MangaDex",
        lang: "pt-BR",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/berserk",
        remote_id: Some("300".to_owned()),
        title: "Berserk",
    })
    .await?;

    let ch1 = create_chapter_row(&manga, "b1", "Cap. 1", Some(1.0), 1, None, true).await?;
    let ch2 = create_chapter_row(&manga, "b2", "Cap. 2", Some(2.0), 2, None, true).await?;

    let entry_a = create!(LibraryEntry {
        user: &user_a,
        manga: &manga,
    })
    .await?;
    let entry_b = create!(LibraryEntry {
        user: &user_b,
        manga: &manga,
    })
    .await?;

    TrackingService::configure_baseline(&user_a, entry_a, BaselineAction::FromBeginning).await?;
    TrackingService::configure_baseline(&user_b, entry_b, BaselineAction::FromBeginning).await?;

    let (rel_path, size) = create_ready_cbz(&manga, &ch2).await?;
    let dl = create!(ChapterDownload {
        chapter: &ch2,
        requested_by_user_id: user_a.id,
        status: DownloadStatus::Completed,
        total_pages: 1,
        downloaded_pages: 1,
        storage_path: Some(rel_path.clone()),
        file_size_bytes: Some(size),
        attempts: 1,
        completed_at: Some(laravel::now()),
    })
    .await?;

    // CBZ existence alone must NOT create any UserChapterDownload row.
    assert!(
        UserChapterDownload::query()
            .filter(UserChapterDownload::chapter_id.eq(ch2.id))
            .get()
            .await?
            .is_empty()
    );

    // HEAD request must NOT record acquisition.
    let _head_resp = app
        .request(
            laravel::http::Method::HEAD,
            &format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch2.id),
        )
        .header("authorization", basic_auth_header("user_a", "secret-a-123"))
        .await;
    assert!(
        UserChapterDownload::first_where(
            UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id)
        )
        .await?
        .is_none()
    );

    // Unauthorized intruder gets 403/404 and NO record.
    let unauth_resp = app
        .get(&format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch2.id))
        .header("authorization", basic_auth_header("intruder", "secret-c-123"))
        .await;
    assert!(
        unauth_resp.status().as_u16() == 403 || unauth_resp.status().as_u16() == 404,
        "Expected 403 or 404, got {}",
        unauth_resp.status()
    );
    assert!(
        UserChapterDownload::first_where(UserChapterDownload::user_id.eq(intruder.id))
            .await?
            .is_none()
    );

    // Non-EOF Range request (bytes=0-10) must NOT record acquisition.
    let partial_resp = app
        .get(&format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch2.id))
        .header("authorization", basic_auth_header("user_a", "secret-a-123"))
        .header("range", "bytes=0-10")
        .await;
    assert_eq!(partial_resp.status().as_u16(), 206);
    assert!(
        UserChapterDownload::first_where(
            UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id)
        )
        .await?
        .is_none()
    );

    // Full GET delivery via OPDS records acquisition for user_a only!
    app.get(&format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch2.id))
        .header("authorization", basic_auth_header("user_a", "secret-a-123"))
        .await
        .assert_ok();

    let rec_a = UserChapterDownload::first_where(
        UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id),
    )
    .await?
    .expect("Expected user_a acquisition record");
    assert_eq!(rec_a.download_count, 1);

    // User B still has ch2 pending!
    let overview_b = ReleasesQuery::user_overview(user_b.id).await?;
    assert_eq!(overview_b.pending_chapters_count, 2);

    // User A only has ch1 pending now.
    let overview_a = ReleasesQuery::user_overview(user_a.id).await?;
    assert_eq!(overview_a.pending_chapters_count, 1);
    assert_eq!(overview_a.groups[0].pending_chapters[0].chapter.id, ch1.id);

    // Repeated download via web `/downloads/{id}/file` increments download_count.
    app.get(&format!("/downloads/{}/file", dl.id))
        .acting_as(&user_a)
        .await
        .assert_ok();
    let rec_a_2 = UserChapterDownload::first_where(
        UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id),
    )
    .await?
    .unwrap();
    assert_eq!(rec_a_2.download_count, 2);

    // Restoring ch2 to releases brings it back without deleting history.
    app.post(&format!("/releases/chapters/{}/restore", ch2.id))
        .acting_as(&user_a)
        .json(&serde_json::json!({}))
        .await
        .assert_redirect();
    let overview_a_restored = ReleasesQuery::user_overview(user_a.id).await?;
    assert_eq!(overview_a_restored.pending_chapters_count, 2);
    let rec_after_restore = UserChapterDownload::first_where(
        UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id),
    )
    .await?
    .unwrap();
    assert_eq!(rec_after_restore.download_count, 2);
    assert!(rec_after_restore.restored_to_releases_at.is_some());

    // Deleting CBZ file + ChapterDownload row preserves UserChapterDownload history.
    let abs_cbz = DownloadManager::storage_root().join(&rel_path);
    let _ = tokio::fs::remove_file(abs_cbz).await;
    dl.delete().await?;
    assert!(
        UserChapterDownload::first_where(
            UserChapterDownload::user_id.eq(user_a.id) & UserChapterDownload::chapter_id.eq(ch2.id),
        )
        .await?
        .is_some()
    );

    // Concurrent record_delivery calls do not create duplicate rows.
    let (r1, r2) = tokio::join!(
        AcquisitionHistory::record_delivery(user_b.id, ch1.id, false),
        AcquisitionHistory::record_delivery(user_b.id, ch1.id, false),
    );
    r1?;
    r2?;
    let rows_b = UserChapterDownload::query()
        .filter(
            UserChapterDownload::user_id.eq(user_b.id)
                & UserChapterDownload::chapter_id.eq(ch1.id),
        )
        .get()
        .await?;
    assert_eq!(rows_b.len(), 1);
    assert_eq!(rows_b[0].download_count, 2);

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn discovery_scheduler_deduplicates_handles_failures_and_enforces_rate_limits(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let (provider, state) = MockCatalogProvider::new();
    app.swap_as(Arc::new(provider) as Arc<dyn CatalogProvider>);

    let user_a = create!(User::factory() {
        email: "sched-a@example.com",
        name: "Sched A",
    })
    .await?;
    let user_b = create!(User::factory() {
        email: "sched-b@example.com",
        name: "Sched B",
    })
    .await?;

    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-4",
        name: "MangaDex",
        lang: "pt-BR",
    })
    .await?;
    let shared_manga = create!(Manga {
        source: &source,
        external_id: "/manga/shared",
        remote_id: Some("401".to_owned()),
        title: "Shared Manga",
    })
    .await?;
    let failing_manga = create!(Manga {
        source: &source,
        external_id: "/manga/failing",
        remote_id: Some("402".to_owned()),
        title: "Failing Manga",
    })
    .await?;
    let disabled_manga = create!(Manga {
        source: &source,
        external_id: "/manga/disabled",
        remote_id: Some("403".to_owned()),
        title: "Disabled Manga",
    })
    .await?;

    // Existing chapter on failing manga must be preserved when source fails.
    let existing_ch =
        create_chapter_row(&failing_manga, "f1", "Cap. 1", Some(1.0), 1, None, true).await?;

    for u in [&user_a, &user_b] {
        create!(LibraryEntry {
            user: u,
            manga: &shared_manga,
            tracking_enabled: true,
            tracking_initialized_at: Some(laravel::now()),
        })
        .await?;
    }
    create!(LibraryEntry {
        user: &user_a,
        manga: &failing_manga,
        tracking_enabled: true,
        tracking_initialized_at: Some(laravel::now()),
    })
    .await?;
    create!(LibraryEntry {
        user: &user_a,
        manga: &disabled_manga,
        tracking_enabled: false,
        tracking_initialized_at: Some(laravel::now()),
    })
    .await?;

    {
        let mut guard = state.lock().unwrap();
        guard.chapters_by_manga.insert(
            "401".to_owned(),
            vec![
                RemoteChapter {
                    external_id: "/ch/s1".to_owned(),
                    remote_id: "s1".to_owned(),
                    name: "Capítulo 1".to_owned(),
                    chapter_number: Some(1.0),
                    uploaded_at_ms: Some(1_700_000_000_000),
                    scanlator: None,
                    source_order: 1,
                    page_count: Some(10),
                },
                RemoteChapter {
                    external_id: "/ch/s2".to_owned(),
                    remote_id: "s2".to_owned(),
                    name: "Capítulo 2".to_owned(),
                    chapter_number: Some(2.0),
                    uploaded_at_ms: Some(1_700_000_500_000),
                    scanlator: None,
                    source_order: 2,
                    page_count: Some(12),
                },
            ],
        );
        guard
            .failing_mangas
            .insert("402".to_owned(), "Cloudflare 403".to_owned());
    }

    let fake = queue::fake();

    // Scheduler dispatches 1 job for shared_manga (deduplicated across 2 users) + 1 for failing_manga, skips disabled_manga.
    let dispatched = DiscoveryService::dispatch_due_updates().await?;
    assert_eq!(dispatched.enqueued, 2);
    fake.assert_pushed::<RefreshMangaChaptersJob>();

    // Calling CheckLibraryUpdatesJob again while jobs are pending/locked must not duplicate.
    let job = CheckLibraryUpdatesJob;
    job.handle().await?;
    let second_dispatch = DiscoveryService::dispatch_due_updates().await?;
    assert_eq!(second_dispatch.enqueued, 0);

    // Execute refresh directly on shared_manga and failing_manga.
    let provider_ref = laravel::resolve::<dyn CatalogProvider>().await?;
    DiscoveryService::refresh_manga(shared_manga.id, &*provider_ref).await?;
    // Running again must update without duplicating rows.
    DiscoveryService::refresh_manga(shared_manga.id, &*provider_ref).await?;

    let persisted_shared = Chapter::query()
        .filter(Chapter::manga_id.eq(shared_manga.id))
        .get()
        .await?;
    assert_eq!(persisted_shared.len(), 2);

    DiscoveryService::refresh_manga(failing_manga.id, &*provider_ref).await?;

    // Existing chapter preserved despite failure; consecutive_failures incremented.
    assert!(Chapter::find(existing_ch.id).await?.is_some());
    let fail_state = MangaUpdateState::first_where(MangaUpdateState::manga_id.eq(failing_manga.id))
        .await?
        .expect("Expected failure state");
    assert_eq!(fail_state.consecutive_failures, 1);
    assert!(
        fail_state
            .last_error
            .as_deref()
            .unwrap_or("")
            .contains("Cloudflare")
    );

    // Neither discovery nor refresh generated CBZ or called fetch_chapter_pages.
    assert_eq!(
        state.lock().unwrap().fetch_pages_calls.load(Ordering::SeqCst),
        0
    );
    assert!(
        ChapterDownload::query()
            .filter(ChapterDownload::chapter_id.eq(persisted_shared[0].id))
            .get()
            .await?
            .is_empty()
    );

    // Manual refresh route requires auth and enforces rate limiting (5/min).
    for _ in 0..5 {
        app.post("/releases/refresh")
            .acting_as(&user_a)
            .json(&serde_json::json!({}))
            .await
            .assert_redirect();
    }
    let throttled = app
        .post("/releases/refresh")
        .acting_as(&user_a)
        .json(&serde_json::json!({}))
        .await;
    assert_eq!(throttled.status().as_u16(), 429);

    Ok(())
}

#[laravel::test(app = app_with_small_opds_pages)]
async fn opds_releases_feeds_work_offline_paginate_escape_xml_and_update_on_acquisition(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let (provider, state) = MockCatalogProvider::new();
    // Mark provider offline: OPDS feeds must still work purely from DB!
    state.lock().unwrap().fail_all = true;
    app.swap_as(Arc::new(provider) as Arc<dyn CatalogProvider>);

    let user = create_opds_user("opds-rel@example.com", "kindle_user", "kindle-pass-123").await?;
    let _other_user =
        create_opds_user("opds-other@example.com", "other_user", "other-pass-123").await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-5",
        name: "MangaDex",
        lang: "pt-BR",
    })
    .await?;

    let manga_a = create!(Manga {
        source: &source,
        external_id: "/manga/csm",
        remote_id: Some("501".to_owned()),
        title: "Chainsaw & <Man>",
    })
    .await?;
    let manga_empty = create!(Manga {
        source: &source,
        external_id: "/manga/empty",
        remote_id: Some("502".to_owned()),
        title: "Empty Releases Manga",
    })
    .await?;

    let ch1 = create_chapter_row(&manga_a, "cm1", "Cap. 1 <Início>", Some(1.0), 1, None, true).await?;
    let _ch2 = create_chapter_row(&manga_a, "cm2", "Cap. 2 & Meio", Some(2.0), 2, None, true).await?;
    let _ch3 =
        create_chapter_row(&manga_a, "cm3", "Cap. 3 \"Fim\"", Some(3.0), 3, None, true).await?;
    let _ch4 = create_chapter_row(&manga_a, "cm4", "Cap. 4", Some(4.0), 4, None, true).await?;
    let _ch5 = create_chapter_row(&manga_a, "cm5", "Cap. 5", Some(5.0), 5, None, true).await?;
    let _ch6 = create_chapter_row(&manga_a, "cm6", "Cap. 6", Some(6.0), 6, None, true).await?;

    let entry_a = create!(LibraryEntry {
        user: &user,
        manga: &manga_a,
    })
    .await?;
    let entry_empty = create!(LibraryEntry {
        user: &user,
        manga: &manga_empty,
    })
    .await?;

    TrackingService::configure_baseline(&user, entry_a, BaselineAction::FromBeginning).await?;
    TrackingService::configure_baseline(&user, entry_empty, BaselineAction::AllCurrent).await?;

    // Unauthenticated OPDS rejected.
    app.get("/opds/releases").await.assert_unauthorized();

    // Root OPDS feed shows Novos capítulos (6).
    let root_resp = app
        .get("/opds")
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await;
    root_resp.assert_ok();
    let root_xml = root_resp.text();
    assert_valid_atom_xml(&root_xml);
    assert!(root_xml.contains("Novos capítulos (6)"));

    // Other user sees no pending releases.
    let other_root = app
        .get("/opds")
        .header("authorization", basic_auth_header("other_user", "other-pass-123"))
        .await;
    other_root.assert_ok();
    assert!(other_root.text().contains("Nenhum lançamento pendente no momento."));

    // /opds/releases groups by manga, omits manga_empty, escapes XML special characters.
    let releases_resp = app
        .get("/opds/releases")
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await;
    releases_resp.assert_ok();
    let releases_xml = releases_resp.text();
    assert_valid_atom_xml(&releases_xml);
    assert!(releases_xml.contains("Todos os lançamentos"));
    assert!(releases_xml.contains("Chainsaw &amp; &lt;Man&gt; (6 novos)"));
    assert!(!releases_xml.contains("Empty Releases Manga"));

    // /opds/releases/mangas/{manga} lists chapters in reading order (1..5 on page 1, 6 on page 2).
    let manga_feed_p1 = app
        .get(&format!("/opds/releases/mangas/{}", manga_a.id))
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await;
    manga_feed_p1.assert_ok();
    let manga_p1_xml = manga_feed_p1.text();
    assert_valid_atom_xml(&manga_p1_xml);
    assert!(manga_p1_xml.contains("Cap. 1 &lt;Início&gt;"));
    assert!(manga_p1_xml.contains("Cap. 2 &amp; Meio"));
    assert!(!manga_p1_xml.contains("Cap. 6"));
    assert!(manga_p1_xml.contains("rel=\"next\""));
    assert!(manga_p1_xml.contains(&format!("/opds/mangas/{}/chapters/{}.cbz", manga_a.id, ch1.id)));

    // /opds/releases/all lists newest-first (6..2 on page 1, 1 on page 2) with pagination.
    let all_feed_p1 = app
        .get("/opds/releases/all")
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await;
    all_feed_p1.assert_ok();
    let all_p1_xml = all_feed_p1.text();
    assert_valid_atom_xml(&all_p1_xml);
    assert!(all_p1_xml.contains("Cap. 6"));
    assert!(all_p1_xml.contains("Cap. 2 &amp; Meio"));
    assert!(!all_p1_xml.contains("Cap. 1 &lt;Início&gt;"));

    // Opening all these feeds made 0 Suwayomi calls and 0 CBZ generations!
    assert_eq!(
        state.lock().unwrap().list_chapters_calls.load(Ordering::SeqCst),
        0
    );
    assert_eq!(
        state.lock().unwrap().fetch_pages_calls.load(Ordering::SeqCst),
        0
    );
    assert!(ChapterDownload::query().get().await?.is_empty());

    // Prepare CBZ for ch1 and acquire it via OPDS -> count drops from 3 to 2!
    let (rel_path, size) = create_ready_cbz(&manga_a, &ch1).await?;
    create!(ChapterDownload {
        chapter: &ch1,
        requested_by_user_id: user.id,
        status: DownloadStatus::Completed,
        total_pages: 1,
        downloaded_pages: 1,
        storage_path: Some(rel_path),
        file_size_bytes: Some(size),
        attempts: 1,
        completed_at: Some(laravel::now()),
    })
    .await?;

    app.get(&format!("/opds/mangas/{}/chapters/{}.cbz", manga_a.id, ch1.id))
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await
        .assert_ok();

    let root_after = app
        .get("/opds")
        .header("authorization", basic_auth_header("kindle_user", "kindle-pass-123"))
        .await;
    assert!(root_after.text().contains("Novos capítulos (5)"));

    Ok(())
}
