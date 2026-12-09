use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::reader::chapter_pages_cache_key;
use app::models::User;
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteMangaStatus, RemoteSource, SearchPage, SourceSearchQuery,
};
use async_trait::async_trait;
use laravel::testing::prelude::*;

struct ReaderStubProvider {
    offline: bool,
    fetch_pages_calls: AtomicUsize,
}

impl ReaderStubProvider {
    fn online() -> Self {
        Self {
            offline: false,
            fetch_pages_calls: AtomicUsize::new(0),
        }
    }

    fn offline() -> Self {
        Self {
            offline: true,
            fetch_pages_calls: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl CatalogProvider for ReaderStubProvider {
    fn provider_id(&self) -> &'static str {
        "suwayomi"
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        Ok(ProviderHealth {
            provider: "suwayomi".to_owned(),
            reachable: !self.offline,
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
        if self.offline {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "Suwayomi offline".to_owned(),
            });
        }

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
                remote_id: "303".to_owned(),
                external_id: "/ch/303".to_owned(),
                name: "Chapter 303".to_owned(),
                chapter_number: Some(303.0),
                scanlator: None,
                uploaded_at_ms: None,
                source_order: 3,
                page_count: Some(20),
            },
            RemoteChapter {
                remote_id: "302".to_owned(),
                external_id: "/ch/302".to_owned(),
                name: "Chapter 302".to_owned(),
                chapter_number: Some(302.0),
                scanlator: Some("Scan A".to_owned()),
                uploaded_at_ms: None,
                source_order: 2,
                page_count: Some(2),
            },
            RemoteChapter {
                remote_id: "301".to_owned(),
                external_id: "/ch/301".to_owned(),
                name: "Chapter 301".to_owned(),
                chapter_number: Some(301.0),
                scanlator: None,
                uploaded_at_ms: None,
                source_order: 1,
                page_count: Some(18),
            },
        ])
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
        self.fetch_pages_calls.fetch_add(1, Ordering::SeqCst);

        if manga_ref.remote_id != "42" || chapter_remote_id != "302" {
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
                remote_id: "302".to_owned(),
                external_id: "/ch/302".to_owned(),
                name: "Chapter 302".to_owned(),
                chapter_number: Some(302.0),
                scanlator: Some("Scan A".to_owned()),
                uploaded_at_ms: None,
                source_order: 2,
                page_count: Some(2),
            },
            page_paths: vec![
                "/api/v1/manga/42/chapter/2/page/0".to_owned(),
                "/api/v1/manga/42/chapter/2/page/1".to_owned(),
            ],
        })
    }

    async fn fetch_page_image(&self, page_path: &str) -> Result<CoverStream, CatalogError> {
        match page_path {
            "/api/v1/manga/42/chapter/2/page/0" => Ok(CoverStream::Bytes {
                content_type: "image/jpeg".to_owned(),
                bytes: b"page-zero-jpeg".to_vec(),
            }),
            "/api/v1/manga/42/chapter/2/page/1" => Ok(CoverStream::Bytes {
                content_type: "text/html".to_owned(),
                bytes: b"<html>bad</html>".to_vec(),
            }),
            _ => Err(CatalogError::NotFound {
                provider: "suwayomi",
                resource: page_path.to_owned(),
            }),
        }
    }

    async fn fetch_cover(&self, _reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/jpeg".to_owned(),
            bytes: Vec::new(),
        })
    }
}

#[laravel::test]
fn chapter_pages_cache_key_scopes_by_provider_source_manga_and_chapter() {
    let key_a = chapter_pages_cache_key("suwayomi", "source-a", "42", "302");
    let key_b = chapter_pages_cache_key("suwayomi", "source-b", "42", "302");

    assert_ne!(key_a, key_b);
    assert!(key_a.contains("source-a"));
    assert!(key_b.contains("source-b"));
}

#[laravel::test]
async fn guests_cannot_access_reader_or_chapter_page_proxy(app: Application) {
    app.get("/mangas/42/chapters/302")
        .await
        .assert_redirect_to("/login");

    app.get("/mangas/42/chapters/302/pages/0")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn reader_renders_chapter_caches_pages_and_proxies_images_safely(
    app: Application,
) -> laravel::Result<()> {
    let stub = Arc::new(ReaderStubProvider::online());
    app.swap_as(Arc::clone(&stub) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;

    app.get("/mangas/42/chapters/302")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reader/Show")
        .equals("manga.title", "Vagabond")
        .equals("chapter.name", "Chapter 302")
        .equals("chapter.pageCount", 2)
        .equals("pages.0", "/mangas/42/chapters/302/pages/0")
        .equals("pages.1", "/mangas/42/chapters/302/pages/1")
        .equals("previousChapter.remoteId", "301")
        .equals("nextChapter.remoteId", "303")
        .equals("providerError", serde_json::Value::Null);

    assert_eq!(stub.fetch_pages_calls.load(Ordering::SeqCst), 1);

    // Serving page 0 and page 1 uses the cached page list without re-calling fetch_chapter_pages
    app.get("/mangas/42/chapters/302/pages/0")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "image/jpeg")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("content-security-policy", "default-src 'none'; sandbox")
        .assert_header("cache-control", "private, max-age=3600")
        .assert_see("page-zero-jpeg");

    // Unsafe upstream MIME is downgraded to application/octet-stream
    app.get("/mangas/42/chapters/302/pages/1")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "application/octet-stream")
        .assert_header("x-content-type-options", "nosniff");

    assert_eq!(stub.fetch_pages_calls.load(Ordering::SeqCst), 1);

    // Out-of-bounds page index and mismatched chapter return 404
    app.get("/mangas/42/chapters/302/pages/99")
        .acting_as(&user)
        .await
        .assert_not_found();

    app.get("/mangas/42/chapters/999")
        .acting_as(&user)
        .await
        .assert_not_found();

    app.get("/mangas/42/chapters/999/pages/0")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn reader_renders_graceful_error_when_provider_is_offline(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(ReaderStubProvider::offline()) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/mangas/42/chapters/302")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Reader/Show")
        .has("providerError")
        .equals("chapter", serde_json::Value::Null);

    Ok(())
}
