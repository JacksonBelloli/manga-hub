use std::sync::Arc;

use app::models::{LibraryEntry, Manga, Source, TrackingStatus, User};
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteMangaStatus, RemoteSource, SearchPage, SourceSearchQuery,
};
use async_trait::async_trait;
use laravel::testing::prelude::*;

struct LibraryStubProvider {
    offline: bool,
}

#[async_trait]
impl CatalogProvider for LibraryStubProvider {
    fn provider_id(&self) -> &'static str {
        "suwayomi"
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        if self.offline {
            return Err(CatalogError::Unavailable {
                provider: "suwayomi",
                message: "server down".to_owned(),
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
        Ok(vec![RemoteExtension {
            provider: "suwayomi".to_owned(),
            pkg_name: "eu.kanade.tachiyomi.extension.all.mangadex".to_owned(),
            name: "MangaDex".to_owned(),
            lang: "all".to_owned(),
            version: Some("1.4.0".to_owned()),
            is_installed: true,
            is_obsolete: false,
            has_update: false,
            icon_path: None,
        }])
    }

    async fn list_sources(&self) -> Result<Vec<RemoteSource>, CatalogError> {
        Ok(vec![RemoteSource {
            provider: "suwayomi".to_owned(),
            external_id: "100".to_owned(),
            name: "MangaDex".to_owned(),
            display_name: "MangaDex (EN)".to_owned(),
            lang: "en".to_owned(),
            supports_latest: true,
            is_configurable: false,
            is_nsfw: false,
            icon_path: None,
        }])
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
        Ok(RemoteMangaDetails {
            provider: "suwayomi".to_owned(),
            source_external_id: "100".to_owned(),
            source_name: Some("MangaDex (EN)".to_owned()),
            remote_id: reference.remote_id.clone(),
            external_id: format!("/manga/{}", reference.remote_id),
            title: "Monster".to_owned(),
            author: Some("Naoki Urasawa".to_owned()),
            artist: Some("Naoki Urasawa".to_owned()),
            description: Some("Psychological thriller".to_owned()),
            genres: vec!["Drama".to_owned(), "Mystery".to_owned()],
            status: RemoteMangaStatus::Completed,
            source_url: None,
            cover_key: Some(reference.remote_id.clone()),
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

    async fn fetch_cover(&self, _reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/jpeg".to_owned(),
            bytes: Vec::new(),
        })
    }
}

#[laravel::test]
async fn users_can_add_update_filter_and_remove_library_entries(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(LibraryStubProvider { offline: false }) as Arc<dyn CatalogProvider>);

    let owner = User::factory().create().await?;
    let other_user = User::factory().create().await?;

    app.post("/library")
        .acting_as(&owner)
        .form([("remote_id", "15"), ("tracking_status", "reading")])
        .await
        .assert_redirect();

    let entry = LibraryEntry::first_where(LibraryEntry::user_id.eq(owner.id))
        .await?
        .expect("library entry should be created");
    assert_eq!(entry.tracking_status, TrackingStatus::Reading);

    app.get("/?status=reading")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Library/Index")
        .has_count("items", 1)
        .equals("counts.all", 1)
        .equals("counts.reading", 1)
        .equals("items.0.title", "Monster")
        .equals("items.0.sourceName", "MangaDex (EN)");

    // Another user cannot update or delete owner's entry (hidden with 404)
    app.patch(format!("/library/{}", entry.id))
        .acting_as(&other_user)
        .form([("tracking_status", "completed")])
        .await
        .assert_not_found();

    app.delete(format!("/library/{}", entry.id))
        .acting_as(&other_user)
        .await
        .assert_not_found();

    // Owner updates tracking status
    app.patch(format!("/library/{}", entry.id))
        .acting_as(&owner)
        .form([("tracking_status", "completed")])
        .await
        .assert_redirect();

    let updated = LibraryEntry::find_or_fail(entry.id).await?;
    assert_eq!(updated.tracking_status, TrackingStatus::Completed);

    // Owner removes entry while manga metadata stays intact
    let manga_id = updated.manga_id;
    app.delete(format!("/library/{}", entry.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    assert!(LibraryEntry::find(entry.id).await?.is_none());
    assert!(Manga::find(manga_id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn sources_page_syncs_and_toggles_enabled_flag(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(LibraryStubProvider { offline: false }) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/sources")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Sources/Index")
        .equals("health.reachable", true)
        .has_count("extensions", 1)
        .has_count("sources", 1)
        .equals("sources.0.isEnabled", true);

    let source = Source::first_where(Source::external_id.eq("100"))
        .await?
        .expect("source should be synced");

    app.patch(format!("/sources/{}", source.id))
        .acting_as(&user)
        .form([("is_enabled", "false")])
        .await
        .assert_redirect();

    let disabled = Source::find_or_fail(source.id).await?;
    assert!(!disabled.is_enabled);

    Ok(())
}

#[laravel::test]
async fn sources_page_handles_offline_provider_gracefully(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(LibraryStubProvider { offline: true }) as Arc<dyn CatalogProvider>);
    let user = User::factory().create().await?;

    app.get("/sources")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Sources/Index")
        .equals("health.reachable", false)
        .has("providerError");

    Ok(())
}
