use std::sync::Arc;

use app::config::mangahub::MangaHubConfig;
use app::config::services::SuwayomiConfig;
use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteSource, SearchPage, SourceSearchQuery,
};
use app::services::suwayomi;
use async_trait::async_trait;
use laravel::testing::prelude::*;

struct FakeCatalogProvider;

#[async_trait]
impl CatalogProvider for FakeCatalogProvider {
    fn provider_id(&self) -> &'static str {
        "fake"
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        Ok(ProviderHealth {
            provider: "fake".to_owned(),
            reachable: true,
            version: Some("1.0.0".to_owned()),
            build_type: Some("Test".to_owned()),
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
            provider: "fake",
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
            provider: "fake",
            resource: format!("{}/{chapter_remote_id}", manga_ref.remote_id),
        })
    }

    async fn fetch_page_image(&self, _page_path: &str) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/png".to_owned(),
            bytes: Vec::new(),
        })
    }

    async fn fetch_cover(&self, _reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        Ok(CoverStream::Bytes {
            content_type: "image/png".to_owned(),
            bytes: Vec::new(),
        })
    }
}

fn app_with_custom_config() -> Application {
    app::testing::configure()
        .with_envs([
            ("MANGAHUB_ALLOW_REGISTRATION", "false"),
            ("SUWAYOMI_URL", "http://suwayomi:4567/"),
            ("SUWAYOMI_TIMEOUT", "20"),
            ("SUWAYOMI_CONNECT_TIMEOUT", "3"),
            ("SUWAYOMI_AUTH_USER", "reader"),
            ("SUWAYOMI_AUTH_PASSWORD", "secret"),
        ])
        .create()
}

#[laravel::test]
fn mangahub_and_suwayomi_configs_load_defaults(_app: Application) {
    let config = laravel::config();
    let mangahub = config.section::<MangaHubConfig>();
    assert!(mangahub.allow_registration);

    let suwayomi_config = config.section::<SuwayomiConfig>();
    assert_eq!(suwayomi_config.base_url(), "http://127.0.0.1:4567");
    assert_eq!(suwayomi_config.timeout, 15.seconds());
    assert_eq!(suwayomi_config.connect_timeout, 5.seconds());
    assert_eq!(suwayomi_config.basic_auth(), None);
}

#[laravel::test(app = app_with_custom_config)]
fn mangahub_and_suwayomi_configs_respect_env_overrides(_app: Application) {
    let config = laravel::config();
    let mangahub = config.section::<MangaHubConfig>();
    assert!(!mangahub.allow_registration);

    let suwayomi_config = config.section::<SuwayomiConfig>();
    assert_eq!(suwayomi_config.base_url(), "http://suwayomi:4567");
    assert_eq!(suwayomi_config.timeout, 20.seconds());
    assert_eq!(suwayomi_config.connect_timeout, 3.seconds());
    assert_eq!(suwayomi_config.basic_auth(), Some(("reader", "secret")));
}

#[laravel::test]
async fn catalog_provider_resolves_suwayomi_by_default(_app: Application) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    assert_eq!(provider.provider_id(), suwayomi::PROVIDER_ID);

    Ok(())
}

#[laravel::test]
async fn catalog_provider_contract_can_be_swapped_in_tests(
    app: Application,
) -> laravel::Result<()> {
    app.swap_as(Arc::new(FakeCatalogProvider) as Arc<dyn CatalogProvider>);

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    let health = provider.health_check().await?;

    assert_eq!(provider.provider_id(), "fake");
    assert!(health.reachable);
    assert_eq!(health.version.as_deref(), Some("1.0.0"));

    Ok(())
}

#[laravel::test]
fn catalog_errors_map_to_expected_http_statuses() {
    let unavailable: laravel::Error = CatalogError::Unavailable {
        provider: "suwayomi",
        message: "connection refused".to_owned(),
    }
    .into();
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);

    let timeout: laravel::Error = CatalogError::Timeout {
        provider: "suwayomi",
    }
    .into();
    assert_eq!(timeout.status(), StatusCode::GATEWAY_TIMEOUT);

    let upstream: laravel::Error = CatalogError::UpstreamHttp {
        provider: "suwayomi",
        status: 500,
        message: "internal error".to_owned(),
    }
    .into();
    assert_eq!(upstream.status(), StatusCode::BAD_GATEWAY);

    let not_found: laravel::Error = CatalogError::NotFound {
        provider: "suwayomi",
        resource: "manga/42".to_owned(),
    }
    .into();
    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);

    let unsupported: laravel::Error = CatalogError::Unsupported {
        provider: "suwayomi",
        operation: "health_check",
    }
    .into();
    assert_eq!(unsupported.status(), StatusCode::NOT_IMPLEMENTED);
}

#[laravel::test]
async fn health_endpoint_is_up_and_errors_are_not_cached(app: Application) {
    app.get("/up").await.assert_ok();

    app.get("/route-that-does-not-exist")
        .await
        .assert_not_found()
        .assert_header("cache-control", "no-store");
}
