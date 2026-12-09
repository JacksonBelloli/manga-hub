use std::sync::Arc;

use app::models::{LibraryEntry, Manga, Source, User};
use app::services::catalog::{
    CatalogError, CatalogMangaSummary, CatalogProvider, CoverStream, MultiSourceSearchResult,
    ProviderHealth, RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails,
    RemoteMangaRef, RemoteMangaStatus, RemoteSource, SearchPage, SourceSearchFailure,
    SourceSearchQuery,
};
use async_trait::async_trait;
use laravel::model::create;
use laravel::testing::prelude::*;

struct StubCatalogProvider {
    fail_all: bool,
}

impl StubCatalogProvider {
    fn online() -> Self {
        Self { fail_all: false }
    }

    fn offline() -> Self {
        Self { fail_all: true }
    }
}

#[async_trait]
impl CatalogProvider for StubCatalogProvider {
    fn provider_id(&self) -> &'static str {
        "suwayomi"
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        if self.fail_all {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "connection refused".to_owned(),
            });
        }

        Ok(ProviderHealth {
            provider: "suwayomi".to_owned(),
            reachable: true,
            version: Some("v2.4.2373".to_owned()),
            build_type: Some("Stable".to_owned()),
        })
    }

    async fn list_extensions(&self) -> Result<Vec<RemoteExtension>, CatalogError> {
        if self.fail_all {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "offline".to_owned(),
            });
        }

        Ok(vec![])
    }

    async fn list_sources(&self) -> Result<Vec<RemoteSource>, CatalogError> {
        if self.fail_all {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "Suwayomi offline".to_owned(),
            });
        }

        Ok(vec![
            RemoteSource {
                provider: "suwayomi".to_owned(),
                external_id: "100".to_owned(),
                name: "MangaDex".to_owned(),
                display_name: "MangaDex (EN)".to_owned(),
                lang: "en".to_owned(),
                supports_latest: true,
                is_configurable: false,
                is_nsfw: false,
                icon_path: None,
            },
            RemoteSource {
                provider: "suwayomi".to_owned(),
                external_id: "200".to_owned(),
                name: "Broken Source".to_owned(),
                display_name: "Broken Source (PT)".to_owned(),
                lang: "pt-BR".to_owned(),
                supports_latest: false,
                is_configurable: false,
                is_nsfw: false,
                icon_path: None,
            },
        ])
    }

    async fn search_source(&self, query: &SourceSearchQuery) -> Result<SearchPage, CatalogError> {
        Ok(SearchPage {
            items: vec![CatalogMangaSummary {
                provider: "suwayomi".to_owned(),
                source_external_id: query.source_external_id.clone(),
                source_name: Some("MangaDex (EN)".to_owned()),
                remote_id: "42".to_owned(),
                external_id: "/manga/vagabond".to_owned(),
                title: "Vagabond".to_owned(),
                author: Some("Takehiko Inoue".to_owned()),
                description: Some("Samurai epic".to_owned()),
                status: RemoteMangaStatus::Hiatus,
                cover_key: Some("42".to_owned()),
            }],
            page: query.page,
            has_next_page: true,
        })
    }

    async fn search_sources(
        &self,
        _source_external_ids: &[String],
        _query: &str,
        _page: u32,
    ) -> MultiSourceSearchResult {
        MultiSourceSearchResult {
            items: vec![CatalogMangaSummary {
                provider: "suwayomi".to_owned(),
                source_external_id: "100".to_owned(),
                source_name: Some("MangaDex (EN)".to_owned()),
                remote_id: "7".to_owned(),
                external_id: "/manga/berserk".to_owned(),
                title: "Berserk".to_owned(),
                author: Some("Kentaro Miura".to_owned()),
                description: None,
                status: RemoteMangaStatus::Ongoing,
                cover_key: Some("7".to_owned()),
            }],
            failures: vec![SourceSearchFailure {
                source_external_id: "200".to_owned(),
                reason: "timeout".to_owned(),
            }],
            has_next_page: false,
        }
    }

    async fn get_manga(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<RemoteMangaDetails, CatalogError> {
        if self.fail_all {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "Suwayomi offline".to_owned(),
            });
        }

        if reference.remote_id == "999" {
            return Err(CatalogError::NotFound {
                provider: "suwayomi",
                resource: "999".to_owned(),
            });
        }

        Ok(RemoteMangaDetails {
            provider: "suwayomi".to_owned(),
            source_external_id: "100".to_owned(),
            source_name: Some("MangaDex (EN)".to_owned()),
            remote_id: reference.remote_id.clone(),
            external_id: "/manga/vagabond".to_owned(),
            title: "Vagabond".to_owned(),
            author: Some("Takehiko Inoue".to_owned()),
            artist: Some("Takehiko Inoue".to_owned()),
            description: Some("A tale of Miyamoto Musashi.".to_owned()),
            genres: vec!["Action".to_owned(), "Historical".to_owned()],
            status: RemoteMangaStatus::Hiatus,
            source_url: Some("https://mangadex.org/title/vagabond".to_owned()),
            cover_key: Some(reference.remote_id.clone()),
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
                page_count: Some(22),
            },
            RemoteChapter {
                remote_id: "301".to_owned(),
                external_id: "/ch/301".to_owned(),
                name: "Chapter 301".to_owned(),
                chapter_number: Some(301.0),
                scanlator: None,
                uploaded_at_ms: None,
                source_order: 1,
                page_count: None,
            },
        ])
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
            return Ok(CoverStream::Bytes {
                content_type: "image/webp".to_owned(),
                bytes: b"webp-image-data".to_vec(),
            });
        }

        if reference.remote_id == "77" {
            return Ok(CoverStream::Bytes {
                content_type: "image/svg+xml".to_owned(),
                bytes: b"<svg></svg>".to_vec(),
            });
        }

        Err(CatalogError::NotFound {
            provider: "suwayomi",
            resource: reference.remote_id.clone(),
        })
    }
}

#[laravel::test]
async fn catalog_searches_specific_source_and_marks_saved_library_items(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(StubCatalogProvider::online()) as Arc<dyn CatalogProvider>);

    let user = User::factory().create().await?;
    let source = create!(Source {
        provider: "suwayomi",
        external_id: "100",
        name: "MangaDex (EN)",
    })
    .await?;
    let manga = create!(Manga {
        source: &source,
        external_id: "/manga/vagabond",
        remote_id: "42",
        title: "Vagabond",
    })
    .await?;
    create!(LibraryEntry {
        user: &user,
        manga: &manga,
    })
    .await?;

    app.get("/catalog?q=vagabond&source=100&page=2")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Catalog/Index")
        .has_count("sources", 2)
        .equals("results.page", 2)
        .equals("results.hasNextPage", true)
        .first("results.items", |item| {
            item.equals("title", "Vagabond")
                .equals("coverUrl", "/covers/42")
                .equals("inLibrary", true)
                .etc()
        });

    Ok(())
}

#[laravel::test]
async fn catalog_multi_source_search_reports_partial_failures(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(StubCatalogProvider::online()) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/catalog?q=berserk")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Catalog/Index")
        .has_count("results.items", 1)
        .has_count("results.failures", 1)
        .equals("results.items.0.title", "Berserk");

    Ok(())
}

#[laravel::test]
async fn catalog_renders_graceful_error_when_provider_is_offline(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(StubCatalogProvider::offline()) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/catalog")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Catalog/Index")
        .has("providerError")
        .equals("results", serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn manga_details_page_shows_metadata_and_loads_deferred_chapters(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(StubCatalogProvider::online()) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    let page = app
        .get("/mangas/42")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia();

    page.component("Mangas/Show")
        .equals("manga.title", "Vagabond")
        .equals("manga.author", "Takehiko Inoue")
        .equals("manga.coverUrl", "/covers/42")
        .missing("chapters")
        .deferred("chapters", &["chapters"]);

    page.load_deferred_props()
        .await
        .has_count("chapters.items", 2)
        .equals("chapters.items.0.name", "Chapter 302")
        .equals("chapters.error", serde_json::Value::Null);

    app.get("/mangas/999")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn cover_proxy_streams_images_with_cache_headers(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(StubCatalogProvider::online()) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/covers/42")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "image/webp")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("content-security-policy", "default-src 'none'; sandbox")
        .assert_header(
            "cache-control",
            "public, max-age=86400, stale-while-revalidate=604800",
        )
        .assert_see("webp-image-data");

    app.get("/covers/77")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "application/octet-stream")
        .assert_header("x-content-type-options", "nosniff");

    app.get("/covers/999")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}
