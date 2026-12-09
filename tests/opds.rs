use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::jobs::DownloadChapterJob;
use app::models::{
    Chapter, ChapterDownload, DownloadStatus, LibraryEntry, Manga, OpdsCredential, Source, User,
};
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteSource, SearchPage, SourceSearchQuery,
};
use app::services::downloads::DownloadManager;
use app::services::storage::cbz::{CbzBuildRequest, CbzBuilder, ComicInfo};
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;

static OPDS_STORAGE_COUNTER: AtomicUsize = AtomicUsize::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn unique_opds_storage(label: &str) -> PathBuf {
    let seq = OPDS_STORAGE_COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "mangahub-opds-{label}-{}-{seq}",
        std::process::id()
    ))
}

fn app_with_isolated_storage() -> Application {
    let dir = unique_opds_storage("storage");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .create()
}

fn app_requiring_https() -> Application {
    let dir = unique_opds_storage("https");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_OPDS_REQUIRE_HTTPS", "true")
        .create()
}

fn app_requiring_https_behind_trusted_proxy() -> Application {
    let dir = unique_opds_storage("https-proxy");
    app::testing::configure()
        .with_env("MANGAHUB_STORAGE_PATH", dir.to_string_lossy().as_ref())
        .with_env("MANGAHUB_OPDS_REQUIRE_HTTPS", "true")
        .with_env("MANGAHUB_TRUSTED_PROXIES", "127.0.0.1")
        .create()
}

fn app_with_small_pages_and_no_wait() -> Application {
    let dir = unique_opds_storage("paginated");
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
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0xFF, 0xD9,
    ]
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

struct OpdsCoverStub;

#[async_trait]
impl CatalogProvider for OpdsCoverStub {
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
        _reference: &RemoteMangaRef,
    ) -> Result<Vec<RemoteChapter>, CatalogError> {
        Ok(Vec::new())
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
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
        if reference.remote_id == "42" {
            Ok(CoverStream::Bytes {
                content_type: "image/jpeg".to_owned(),
                bytes: sample_jpeg(),
            })
        } else {
            Err(CatalogError::NotFound {
                provider: "suwayomi",
                resource: reference.remote_id.clone(),
            })
        }
    }
}

#[laravel::test(app = app_with_isolated_storage)]
async fn opds_rejects_guests_main_account_passwords_and_throttles_failures(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());

    let user = create!(User::factory() {
        email: "owner@example.com",
        password: "main-account-password",
    })
    .await?;

    create!(OpdsCredential {
        user: &user,
        username: "kindle-owner",
        password_hash: "dedicated-opds-secret",
    })
    .await?;

    // Unauthenticated OPDS requests must return 401 + WWW-Authenticate (never 302 to /login)
    app.get("/opds")
        .header("accept", "application/atom+xml")
        .await
        .assert_unauthorized()
        .assert_header(
            "www-authenticate",
            "Basic realm=\"MangaHub OPDS\", charset=\"UTF-8\"",
        );

    app.get("/opds/chapters/1.cbz")
        .await
        .assert_unauthorized()
        .assert_header(
            "www-authenticate",
            "Basic realm=\"MangaHub OPDS\", charset=\"UTF-8\"",
        );

    // Main account credentials MUST NOT work on OPDS
    app.get("/opds")
        .header(
            "authorization",
            basic_auth_header("owner@example.com", "main-account-password"),
        )
        .await
        .assert_unauthorized();

    app.get("/opds")
        .header(
            "authorization",
            basic_auth_header("kindle-owner", "main-account-password"),
        )
        .await
        .assert_unauthorized();

    // Brute-force attempts are throttled after 10 failures per minute
    for _ in 0..10 {
        app.get("/opds")
            .with_ip([198, 51, 100, 77])
            .header(
                "authorization",
                basic_auth_header("kindle-owner", "wrong-secret"),
            )
            .await
            .assert_unauthorized();
    }

    app.get("/opds")
        .with_ip([198, 51, 100, 77])
        .header(
            "authorization",
            basic_auth_header("kindle-owner", "dedicated-opds-secret"),
        )
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test(app = app_requiring_https)]
async fn opds_enforces_https_when_required(app: Application) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());

    let user = User::factory().create().await?;
    create!(OpdsCredential {
        user: &user,
        username: "tls-reader",
        password_hash: "tls-secret-1234",
    })
    .await?;

    app.get("http://localhost/opds")
        .header(
            "authorization",
            basic_auth_header("tls-reader", "tls-secret-1234"),
        )
        .await
        .assert_forbidden()
        .assert_see("HTTPS is required");

    app.get("http://localhost/opds")
        .header(
            "authorization",
            basic_auth_header("tls-reader", "tls-secret-1234"),
        )
        .header("x-forwarded-proto", "https")
        .await
        .assert_forbidden();

    app.get("https://localhost/opds")
        .header(
            "authorization",
            basic_auth_header("tls-reader", "tls-secret-1234"),
        )
        .await
        .assert_ok()
        .assert_see("<title>MangaHub</title>");

    Ok(())
}

#[laravel::test(app = app_requiring_https_behind_trusted_proxy)]
async fn opds_accepts_https_forwarded_proto_only_from_trusted_proxy(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());

    let user = User::factory().create().await?;
    create!(OpdsCredential {
        user: &user,
        username: "proxy-reader",
        password_hash: "proxy-secret-1234",
    })
    .await?;

    // Request from trusted loopback proxy with X-Forwarded-Proto: https succeeds
    app.get("http://localhost/opds")
        .with_ip([127, 0, 0, 1])
        .header("x-forwarded-proto", "https")
        .header(
            "authorization",
            basic_auth_header("proxy-reader", "proxy-secret-1234"),
        )
        .await
        .assert_ok()
        .assert_see("<title>MangaHub</title>");

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn users_can_create_use_rotate_and_revoke_dedicated_opds_credentials(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());

    let user = User::factory().create().await?;
    let other_user = User::factory().create().await?;

    app.get("/settings/opds")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Opds/Index")
        .equals("credential", serde_json::Value::Null);

    let created = app
        .post("/settings/opds")
        .acting_as(&user)
        .from("/settings/opds")
        .form([("username", "Kindle.Reader")])
        .await;

    created.assert_redirect_to("/settings/opds");

    // Extract the one-time flashed secret via the next Inertia page load
    let settings_page = app
        .get("/settings/opds")
        .acting_as(&user)
        .with_cookies_from(&created)
        .await;

    settings_page
        .assert_ok()
        .assert_inertia()
        .component("Opds/Index")
        .equals("credential.username", "kindle.reader")
        .missing("credential.passwordHash")
        .missing("credential.password_hash");

    // Another user cannot claim the same OPDS username
    app.post("/settings/opds")
        .acting_as(&other_user)
        .from("/settings/opds")
        .form([("username", "kindle.reader")])
        .await
        .assert_redirect_back_with_errors(&["username"]);

    // Verify stored credential exists and revoke deletes it
    let stored = OpdsCredential::first_where(OpdsCredential::user_id.eq(user.id))
        .await?
        .expect("OPDS credential should be persisted");
    assert_eq!(stored.username, "kindle.reader");

    app.delete("/settings/opds")
        .acting_as(&user)
        .from("/settings/opds")
        .await
        .assert_redirect_to("/settings/opds");

    app.assert_model_missing(&stored).await;

    Ok(())
}

#[laravel::test(app = app_with_isolated_storage)]
async fn opds_feeds_serve_valid_xml_and_authorize_shared_cbz_downloads(
    app: Application,
) -> laravel::Result<()> {
    let storage_root = DownloadManager::storage_root();
    let _storage_guard = TempDirGuard(storage_root.clone());
    app.swap_as(Arc::new(OpdsCoverStub) as Arc<dyn CatalogProvider>);

    let requester = User::factory().create().await?;
    let library_peer = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    create!(OpdsCredential {
        user: &requester,
        username: "user-a",
        password_hash: "secret-a",
    })
    .await?;
    create!(OpdsCredential {
        user: &library_peer,
        username: "user-b",
        password_hash: "secret-b",
    })
    .await?;
    create!(OpdsCredential {
        user: &outsider,
        username: "user-c",
        password_hash: "secret-c",
    })
    .await?;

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
        title: "Vagabond & Musashi",
        author: Some("Takehiko Inoue".to_owned()),
    })
    .await?;

    create!(LibraryEntry {
        user: &requester,
        manga: &manga,
    })
    .await?;
    create!(LibraryEntry {
        user: &library_peer,
        manga: &manga,
    })
    .await?;

    let chapter1 = create!(Chapter {
        manga: &manga,
        external_id: "/ch/1",
        remote_id: Some("101".to_owned()),
        name: "Chapter 1",
        chapter_number: Some(1.0),
        source_order: 1,
    })
    .await?;
    let chapter2_pending = create!(Chapter {
        manga: &manga,
        external_id: "/ch/2",
        remote_id: Some("102".to_owned()),
        name: "Chapter 2",
        chapter_number: Some(2.0),
        source_order: 2,
    })
    .await?;

    // Build a real CBZ file on disk
    let tmp_pages = storage_root.join("tmp/test-opds");
    tokio::fs::create_dir_all(&tmp_pages).await?;
    let page_file = tmp_pages.join("0001.jpg");
    tokio::fs::write(&page_file, sample_jpeg()).await?;

    let relative_cbz = format!("{}/chapters/chapter-{}.cbz", manga.id, chapter1.id);
    let cbz_result = CbzBuilder::build(CbzBuildRequest {
        pages: vec![page_file],
        output_path: storage_root.join(&relative_cbz),
        comic_info: ComicInfo {
            series: manga.title.clone(),
            title: chapter1.name.clone(),
            chapter_number: chapter1.chapter_number,
            summary: None,
            writer: manga.author.clone(),
            penciller: None,
            genres: Vec::new(),
            web: None,
            language_iso: Some("en".to_owned()),
            scanlator: None,
            page_count: 1,
        },
    })
    .await?;

    let completed = create!(ChapterDownload {
        requested_by_user_id: Some(requester.id),
        chapter: &chapter1,
        status: DownloadStatus::Completed,
        total_pages: 1,
        downloaded_pages: 1,
        storage_path: Some(relative_cbz.clone()),
        file_size_bytes: Some(cbz_result.size_bytes as i64),
        completed_at: Some(laravel::now()),
    })
    .await?;

    // Pending chapter should NOT appear in OPDS acquisition feeds
    create!(ChapterDownload {
        requested_by_user_id: Some(requester.id),
        chapter: &chapter2_pending,
        status: DownloadStatus::Pending,
    })
    .await?;

    let auth_a = basic_auth_header("user-a", "secret-a");
    let auth_b = basic_auth_header("user-b", "secret-b");
    let auth_c = basic_auth_header("user-c", "secret-c");

    // 1. Root feed
    let root_resp = app
        .get("/opds")
        .header("authorization", &auth_a)
        .await;
    root_resp
        .assert_ok()
        .assert_header(
            "content-type",
            "application/atom+xml;profile=opds-catalog;kind=navigation;charset=utf-8",
        )
        .assert_see("/opds/library")
        .assert_see("/opds/recent");
    assert_valid_atom_xml(&root_resp.text());

    // Confirm last_used_at was updated for user-a
    let cred_a = OpdsCredential::first_where(OpdsCredential::username.eq("user-a"))
        .await?
        .expect("credential should exist");
    assert!(cred_a.last_used_at.is_some());

    // 2. Library feed (shared peer user-b sees the manga too)
    let lib_resp = app
        .get("/opds/library")
        .header("authorization", &auth_b)
        .await;
    lib_resp
        .assert_ok()
        .assert_see("Vagabond &amp; Musashi")
        .assert_see(&format!("/opds/mangas/{}", manga.id))
        .assert_see(&format!("/opds/covers/{}", manga.id));
    assert_valid_atom_xml(&lib_resp.text());

    // 3. Manga chapters dynamic acquisition feed (newest first, on-demand acquisition links)
    let manga_resp = app
        .get(&format!("/opds/mangas/{}", manga.id))
        .header("authorization", &auth_b)
        .await;
    manga_resp
        .assert_ok()
        .assert_header(
            "content-type",
            "application/atom+xml;profile=opds-catalog;kind=acquisition;charset=utf-8",
        )
        .assert_see_in_order(&["Chapter 2", "Chapter 1"])
        .assert_see("http://opds-spec.org/acquisition")
        .assert_see("application/vnd.comicbook+zip")
        .assert_see(&format!(
            "/opds/mangas/{}/chapters/{}.cbz",
            manga.id, chapter1.id
        ));
    assert_valid_atom_xml(&manga_resp.text());

    // 4. Recent feed (ready-only CBZs: includes Completed Chapter 1, excludes Pending Chapter 2)
    let recent_resp = app
        .get("/opds/recent")
        .header("authorization", &auth_a)
        .await;
    recent_resp
        .assert_ok()
        .assert_see("Vagabond &amp; Musashi — Chapter 1")
        .assert_dont_see("Chapter 2")
        .assert_see(&format!("/opds/chapters/{}.cbz", completed.id));
    assert_valid_atom_xml(&recent_resp.text());

    // 5. Cover endpoint streams cover image with security headers
    app.get(&format!("/opds/covers/{}", manga.id))
        .header("authorization", &auth_b)
        .await
        .assert_ok()
        .assert_header("content-type", "image/jpeg")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("content-security-policy", "default-src 'none'; sandbox");

    // 6. Shared peer user-b downloads the CBZ file with proper MIME, filename, and size
    let expected_cbz_bytes = tokio::fs::read(storage_root.join(&relative_cbz)).await?;
    let cbz_resp = app
        .get(&format!("/opds/chapters/{}.cbz", completed.id))
        .header("authorization", &auth_b)
        .await;
    cbz_resp
        .assert_ok()
        .assert_header("content-type", "application/vnd.comicbook+zip")
        .assert_header("content-length", &expected_cbz_bytes.len().to_string())
        .assert_download("vagabond-musashi-chapter-1.cbz");

    // 7. Outsider user-c sees empty feeds and gets 404 on manga, cover, and CBZ
    let outsider_lib = app
        .get("/opds/library")
        .header("authorization", &auth_c)
        .await;
    outsider_lib.assert_ok().assert_dont_see("Vagabond");

    app.get(&format!("/opds/mangas/{}", manga.id))
        .header("authorization", &auth_c)
        .await
        .assert_not_found();

    app.get(&format!("/opds/covers/{}", manga.id))
        .header("authorization", &auth_c)
        .await
        .assert_not_found();

    app.get(&format!("/opds/chapters/{}.cbz", completed.id))
        .header("authorization", &auth_c)
        .await
        .assert_not_found();

    // 8. Malformed CBZ filenames return 404
    app.get("/opds/chapters/not-a-number.cbz")
        .header("authorization", &auth_a)
        .await
        .assert_not_found();

    app.get(&format!("/opds/chapters/{}.zip", completed.id))
        .header("authorization", &auth_a)
        .await
        .assert_not_found();

    Ok(())
}

struct DynamicOpdsStubProvider {
    chapter_count: usize,
    list_chapters_calls: AtomicUsize,
}

impl DynamicOpdsStubProvider {
    fn with_chapters(chapter_count: usize) -> Self {
        Self {
            chapter_count,
            list_chapters_calls: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl CatalogProvider for DynamicOpdsStubProvider {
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
        self.list_chapters_calls.fetch_add(1, Ordering::SeqCst);

        if reference.remote_id != "42" {
            return Ok(Vec::new());
        }

        let mut chapters = Vec::with_capacity(self.chapter_count);
        for num in (1..=self.chapter_count).rev() {
            chapters.push(RemoteChapter {
                remote_id: format!("{}", 1000 + num),
                external_id: format!("/ch/{num}"),
                name: format!("Chapter {num:03}"),
                chapter_number: Some(num as f64),
                scanlator: Some("Scan Team".to_owned()),
                uploaded_at_ms: Some(1_700_000_000_000 + (num as i64) * 60_000),
                source_order: num as i64,
                page_count: Some(2),
            });
        }
        Ok(chapters)
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
        Ok(RemoteChapterPages {
            provider: "suwayomi".to_owned(),
            source_external_id: "src-100".to_owned(),
            manga_remote_id: manga_ref.remote_id.clone(),
            chapter: RemoteChapter {
                remote_id: chapter_remote_id.to_owned(),
                external_id: format!("/ch/{chapter_remote_id}"),
                name: format!("Chapter {chapter_remote_id}"),
                chapter_number: None,
                scanlator: None,
                uploaded_at_ms: None,
                source_order: 1,
                page_count: Some(2),
            },
            page_paths: vec![
                format!("/api/v1/manga/{}/chapter/{chapter_remote_id}/page/0", manga_ref.remote_id),
                format!("/api/v1/manga/{}/chapter/{chapter_remote_id}/page/1", manga_ref.remote_id),
            ],
        })
    }

    async fn fetch_page_image(&self, _page_path: &str) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/jpeg".to_owned(),
            bytes: sample_jpeg(),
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
fn composite_chapter_identity_prevents_cross_source_collisions() {
    let key_source_a = DownloadManager::chapter_identity_key(1, Some("42"), Some("100"), 1);
    let key_source_b = DownloadManager::chapter_identity_key(2, Some("42"), Some("100"), 2);

    assert_ne!(key_source_a, key_source_b);
    assert_eq!(key_source_a, "1:42:100");
    assert_eq!(key_source_b, "2:42:100");
}

#[laravel::test(app = app_with_small_pages_and_no_wait)]
async fn opds_dynamic_catalog_lists_library_paginates_searches_caches_and_never_generates_cbz(
    app: Application,
) -> laravel::Result<()> {
    let _storage_guard = TempDirGuard(DownloadManager::storage_root());
    let queue = queue::fake();
    let stub = Arc::new(DynamicOpdsStubProvider::with_chapters(12));
    app.swap_as(Arc::clone(&stub) as Arc<dyn CatalogProvider>);

    let owner = User::factory().create().await?;
    let other_user = User::factory().create().await?;

    create!(OpdsCredential {
        user: &owner,
        username: "dynamic-owner",
        password_hash: "dynamic-secret",
    })
    .await?;

    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-100",
        name: "MangaDex (EN)",
        lang: "en",
    })
    .await?;

    // 7 mangas in owner's library (none have CBZ yet!), plus 1 manga only in other_user's library
    let primary_manga = create!(Manga {
        source: &source,
        external_id: "/manga/01-berserk",
        remote_id: Some("42".to_owned()),
        title: "01 Berserk",
        author: Some("Kentaro Miura".to_owned()),
    })
    .await?;
    create!(LibraryEntry {
        user: &owner,
        manga: &primary_manga,
    })
    .await?;

    for idx in 2..=7 {
        let extra = create!(Manga {
            source: &source,
            external_id: format!("/manga/{idx:02}-series"),
            remote_id: Some(format!("{}", 100 + idx)),
            title: format!("{idx:02} Series Title"),
        })
        .await?;
        create!(LibraryEntry {
            user: &owner,
            manga: &extra,
        })
        .await?;
    }

    let private_other_manga = create!(Manga {
        source: &source,
        external_id: "/manga/secret-berserk-spinoff",
        remote_id: Some("999".to_owned()),
        title: "Berserk Private Other User",
    })
    .await?;
    create!(LibraryEntry {
        user: &other_user,
        manga: &private_other_manga,
    })
    .await?;

    let auth = basic_auth_header("dynamic-owner", "dynamic-secret");

    // 1. OpenSearch descriptor is valid XML pointing to /opds/search
    let opensearch_resp = app
        .get("/opds/opensearch.xml")
        .header("authorization", &auth)
        .await;
    opensearch_resp
        .assert_ok()
        .assert_header(
            "content-type",
            "application/opensearchdescription+xml; charset=utf-8",
        )
        .assert_see("/opds/search?q={searchTerms}");

    // 2. Library feed lists ALL user mangas (even without pre-downloaded CBZ) and paginates (5 per page)
    let lib_p1 = app
        .get("/opds/library")
        .header("authorization", &auth)
        .await;
    lib_p1
        .assert_ok()
        .assert_see("01 Berserk")
        .assert_see("05 Series Title")
        .assert_dont_see("06 Series Title")
        .assert_dont_see("Berserk Private Other User")
        .assert_see("<opensearch:totalResults>7</opensearch:totalResults>")
        .assert_see("<opensearch:itemsPerPage>5</opensearch:itemsPerPage>")
        .assert_see("rel=\"next\" href=\"/opds/library?page=2\"")
        .assert_see("rel=\"search\" href=\"/opds/opensearch.xml\"");
    assert_valid_atom_xml(&lib_p1.text());

    let lib_p2 = app
        .get("/opds/library?page=2")
        .header("authorization", &auth)
        .await;
    lib_p2
        .assert_ok()
        .assert_see("06 Series Title")
        .assert_see("07 Series Title")
        .assert_dont_see("01 Berserk")
        .assert_see("rel=\"previous\" href=\"/opds/library\"")
        .assert_dont_see("rel=\"next\"");
    assert_valid_atom_xml(&lib_p2.text());

    // 3. Search finds only owner's matching manga and NEVER exposes other_user's manga
    let search_resp = app
        .get("/opds/search?q=berserk")
        .header("authorization", &auth)
        .await;
    search_resp
        .assert_ok()
        .assert_see("01 Berserk")
        .assert_dont_see("02 Series Title")
        .assert_dont_see("Berserk Private Other User")
        .assert_see("<opensearch:totalResults>1</opensearch:totalResults>");
    assert_valid_atom_xml(&search_resp.text());

    // 4. Manga chapters feed syncs from Suwayomi ONCE, paginates newest-first across 3 pages (12 chapters / 5 per page)
    let ch_p1 = app
        .get(&format!("/opds/mangas/{}", primary_manga.id))
        .header("authorization", &auth)
        .await;
    ch_p1
        .assert_ok()
        .assert_see_in_order(&[
            "Chapter 012",
            "Chapter 011",
            "Chapter 010",
            "Chapter 009",
            "Chapter 008",
        ])
        .assert_dont_see("Chapter 007")
        .assert_see(&format!(
            "urn:mangahub:opds:chapter:{}:42:1012",
            source.id
        ))
        .assert_see("<opensearch:totalResults>12</opensearch:totalResults>")
        .assert_see(&format!(
            "rel=\"next\" href=\"/opds/mangas/{}?page=2\"",
            primary_manga.id
        ))
        .assert_see("rel=\"up\" href=\"/opds/library\"");
    assert_valid_atom_xml(&ch_p1.text());

    let ch_p2 = app
        .get(&format!("/opds/mangas/{}?page=2", primary_manga.id))
        .header("authorization", &auth)
        .await;
    ch_p2
        .assert_ok()
        .assert_see_in_order(&["Chapter 007", "Chapter 003"])
        .assert_see(&format!(
            "rel=\"previous\" href=\"/opds/mangas/{}\"",
            primary_manga.id
        ))
        .assert_see(&format!(
            "rel=\"next\" href=\"/opds/mangas/{}?page=3\"",
            primary_manga.id
        ));
    assert_valid_atom_xml(&ch_p2.text());

    let ch_p3 = app
        .get(&format!("/opds/mangas/{}?page=3", primary_manga.id))
        .header("authorization", &auth)
        .await;
    ch_p3
        .assert_ok()
        .assert_see_in_order(&["Chapter 002", "Chapter 001"])
        .assert_dont_see("rel=\"next\"");
    assert_valid_atom_xml(&ch_p3.text());

    // Suwayomi list_chapters was called ONCE thanks to composite-keyed cache TTL
    assert_eq!(stub.list_chapters_calls.load(Ordering::SeqCst), 1);

    // 5. Catalog sync / browsing / searching / pagination NEVER triggers any CBZ job
    app.get("/opds").header("authorization", &auth).await.assert_ok();
    app.get("/opds/recent").header("authorization", &auth).await.assert_ok();
    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test(app = app_with_small_pages_and_no_wait)]
async fn opds_on_demand_acquisition_generates_reuses_deduplicates_retries_and_rejects_corrupt_cbz(
    app: Application,
) -> laravel::Result<()> {
    let storage_root = DownloadManager::storage_root();
    let _storage_guard = TempDirGuard(storage_root.clone());
    app.swap_as(Arc::new(DynamicOpdsStubProvider::with_chapters(3)) as Arc<dyn CatalogProvider>);

    let user_a = User::factory().create().await?;
    let user_b = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    create!(OpdsCredential {
        user: &user_a,
        username: "ondemand-a",
        password_hash: "secret-a",
    })
    .await?;
    create!(OpdsCredential {
        user: &user_b,
        username: "ondemand-b",
        password_hash: "secret-b",
    })
    .await?;
    create!(OpdsCredential {
        user: &outsider,
        username: "ondemand-c",
        password_hash: "secret-c",
    })
    .await?;

    let source = create!(Source {
        provider: "suwayomi",
        external_id: "src-100",
        name: "MangaDex (EN)",
        lang: "en",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/42",
        remote_id: Some("42".to_owned()),
        title: "Vagabond",
        author: Some("Takehiko Inoue".to_owned()),
    })
    .await?;
    let other_manga = create!(Manga {
        source: &source,
        external_id: "/manga/99",
        remote_id: Some("99".to_owned()),
        title: "Other Manga",
    })
    .await?;

    create!(LibraryEntry {
        user: &user_a,
        manga: &manga,
    })
    .await?;
    create!(LibraryEntry {
        user: &user_b,
        manga: &manga,
    })
    .await?;

    let ch1 = create!(Chapter {
        manga: &manga,
        external_id: "/ch/1",
        remote_id: Some("1001".to_owned()),
        name: "Chapter 001",
        chapter_number: Some(1.0),
        source_order: 1,
    })
    .await?;
    let ch2 = create!(Chapter {
        manga: &manga,
        external_id: "/ch/2",
        remote_id: Some("1002".to_owned()),
        name: "Chapter 002",
        chapter_number: Some(2.0),
        source_order: 2,
    })
    .await?;
    let ch_other = create!(Chapter {
        manga: &other_manga,
        external_id: "/ch/other",
        remote_id: Some("2001".to_owned()),
        name: "Other Chapter",
        source_order: 1,
    })
    .await?;

    let auth_a = basic_auth_header("ondemand-a", "secret-a");
    let auth_b = basic_auth_header("ondemand-b", "secret-b");
    let auth_c = basic_auth_header("ondemand-c", "secret-c");

    // 1. Outsider and cross-manga chapter tampering return 404 without enqueueing
    {
        let queue = queue::fake();
        app.get(&format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch1.id))
            .header("authorization", &auth_c)
            .await
            .assert_not_found();

        app.get(&format!(
            "/opds/mangas/{}/chapters/{}.cbz",
            manga.id, ch_other.id
        ))
        .header("authorization", &auth_a)
        .await
        .assert_not_found();

        // HEAD probe does NOT trigger on-demand generation
        app.request(
            laravel::http::Method::HEAD,
            format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch1.id),
        )
        .header("authorization", &auth_a)
        .await
        .assert_ok()
        .assert_header("content-type", "application/vnd.comicbook+zip");

        queue.assert_nothing_pushed();
    }

    // 2. On-demand acquisition with real sync job generates CBZ and immediately delivers 200 OK
    let ch1_url = format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch1.id);
    app.get(&ch1_url)
        .header("authorization", &auth_a)
        .await
        .assert_ok()
        .assert_header("content-type", "application/vnd.comicbook+zip")
        .assert_download("vagabond-chapter-001.cbz");

    let ch1_download = ChapterDownload::first_where(ChapterDownload::chapter_id.eq(ch1.id))
        .await?
        .expect("on-demand download record should exist");
    assert_eq!(ch1_download.status, DownloadStatus::Completed);

    // 3. Reusing already-generated CBZ by another authorized user (user_b) dispatches ZERO jobs
    {
        let queue = queue::fake();
        app.get(&ch1_url)
            .header("authorization", &auth_b)
            .await
            .assert_ok()
            .assert_header("content-type", "application/vnd.comicbook+zip")
            .assert_download("vagabond-chapter-001.cbz");
        queue.assert_nothing_pushed();
    }

    // 4. Async in-progress generation + simultaneous requests from 2 users deduplicate into 1 job and never serve incomplete files
    {
        let queue = queue::fake();
        let ch2_url = format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, ch2.id);

        let (resp_a, resp_b) = tokio::join!(
            app.get(&ch2_url).header("authorization", &auth_a),
            app.get(&ch2_url).header("authorization", &auth_b),
        );

        resp_a
            .assert_status(503)
            .assert_header("retry-after", "10");
        resp_b
            .assert_status(503)
            .assert_header("retry-after", "10");

        // Exactly ONE job dispatched and ONE download row created
        queue.assert_pushed_times::<DownloadChapterJob>(1);
        let ch2_rows = ChapterDownload::query()
            .filter(ChapterDownload::chapter_id.eq(ch2.id))
            .get()
            .await?;
        assert_eq!(ch2_rows.len(), 1);
        assert_eq!(ch2_rows[0].status, DownloadStatus::Pending);

        // Ready-only endpoint never serves an incomplete (Pending) download
        app.get(&format!("/opds/chapters/{}.cbz", ch2_rows[0].id))
            .header("authorization", &auth_a)
            .await
            .assert_not_found();

        // 5. Failed download allows retry on next on-demand request
        let mut ch2_dl = ch2_rows.into_iter().next().unwrap();
        update!(ch2_dl {
            status: DownloadStatus::Failed,
            error_message: Some("network error".to_owned()),
        })
        .await?;

        app.get(&ch2_url)
            .header("authorization", &auth_a)
            .await
            .assert_status(503)
            .assert_header("retry-after", "10");

        queue.assert_pushed_times::<DownloadChapterJob>(2);
        let retried = ChapterDownload::find_or_fail(ch2_dl.id).await?;
        assert_eq!(retried.status, DownloadStatus::Pending);
    }

    // 6. Corrupted / invalid CBZ on disk is NEVER reused (404 on ready-only, regenerates on demand)
    {
        let queue = queue::fake();
        let relative = ch1_download
            .storage_path
            .as_deref()
            .expect("storage path should exist");
        tokio::fs::write(storage_root.join(relative), b"corrupted non-zip bytes").await?;

        // Ready-only endpoint refuses corrupt archive
        app.get(&format!("/opds/chapters/{}.cbz", ch1_download.id))
            .header("authorization", &auth_a)
            .await
            .assert_not_found();

        // On-demand endpoint detects corruption, resets row, and dispatches regeneration job
        app.get(&ch1_url)
            .header("authorization", &auth_a)
            .await
            .assert_status(503)
            .assert_header("retry-after", "10");

        queue.assert_pushed_times::<DownloadChapterJob>(1);
        let regenerated = ChapterDownload::find_or_fail(ch1_download.id).await?;
        assert_eq!(regenerated.status, DownloadStatus::Pending);
        assert!(regenerated.storage_path.is_none());
    }

    Ok(())
}
