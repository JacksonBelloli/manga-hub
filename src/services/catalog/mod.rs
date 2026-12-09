pub mod error;
pub mod types;

use async_trait::async_trait;

pub use error::CatalogError;
pub use types::{
    CatalogMangaSummary, CoverStream, MultiSourceSearchResult, ProviderHealth, RemoteChapter,
    RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef, RemoteMangaStatus,
    RemoteSource, SearchPage, SourceSearchFailure, SourceSearchMode, SourceSearchQuery,
};

#[async_trait]
pub trait CatalogProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError>;

    async fn list_extensions(&self) -> Result<Vec<RemoteExtension>, CatalogError>;

    async fn list_sources(&self) -> Result<Vec<RemoteSource>, CatalogError>;

    async fn search_source(&self, query: &SourceSearchQuery) -> Result<SearchPage, CatalogError>;

    async fn search_sources(
        &self,
        source_external_ids: &[String],
        query: &str,
        page: u32,
    ) -> MultiSourceSearchResult;

    async fn get_manga(&self, reference: &RemoteMangaRef)
    -> Result<RemoteMangaDetails, CatalogError>;

    async fn list_chapters(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<Vec<RemoteChapter>, CatalogError>;

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError>;

    async fn fetch_page_image(&self, page_path: &str) -> Result<CoverStream, CatalogError>;

    async fn fetch_cover(&self, reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError>;
}
