use laravel::cache;
use laravel::prelude::*;

use crate::services::catalog::{
    CatalogError, CatalogProvider, RemoteChapterPages, RemoteMangaRef,
};

const CACHE_TTL_MINUTES: i64 = 15;

pub fn chapter_pages_cache_key(
    provider: &str,
    source_external_id: &str,
    manga_remote_id: &str,
    chapter_remote_id: &str,
) -> String {
    format!("chapter_pages:{provider}:{source_external_id}:{manga_remote_id}:{chapter_remote_id}")
}

fn manga_source_cache_key(provider: &str, manga_remote_id: &str) -> String {
    format!("manga_source:{provider}:{manga_remote_id}")
}

pub async fn load_chapter_pages(
    provider: &dyn CatalogProvider,
    manga_ref: &RemoteMangaRef,
    known_source_external_id: Option<&str>,
    chapter_remote_id: &str,
) -> Result<RemoteChapterPages, CatalogError> {
    let provider_id = provider.provider_id();
    let source_external_id = match known_source_external_id {
        Some(source_id) => source_id.to_owned(),
        None => resolve_manga_source_id(provider, manga_ref).await?,
    };

    let cache_key = chapter_pages_cache_key(
        provider_id,
        &source_external_id,
        &manga_ref.remote_id,
        chapter_remote_id,
    );

    if let Some(cached) = read_cache::<RemoteChapterPages>(&cache_key).await
        && cached.provider == provider_id
        && cached.source_external_id == source_external_id
        && cached.manga_remote_id == manga_ref.remote_id
        && cached.chapter.remote_id == chapter_remote_id
    {
        return Ok(cached);
    }

    let fetched = provider
        .fetch_chapter_pages(manga_ref, chapter_remote_id)
        .await?;

    if fetched.manga_remote_id != manga_ref.remote_id
        || fetched.source_external_id != source_external_id
    {
        return Err(CatalogError::NotFound {
            provider: provider_id,
            resource: format!("manga/{}/chapter/{chapter_remote_id}", manga_ref.remote_id),
        });
    }

    write_cache(&cache_key, &fetched).await;
    write_cache(
        &manga_source_cache_key(provider_id, &manga_ref.remote_id),
        &source_external_id,
    )
    .await;

    Ok(fetched)
}

pub async fn resolve_page_path(
    provider: &dyn CatalogProvider,
    manga_ref: &RemoteMangaRef,
    chapter_remote_id: &str,
    page_index: usize,
) -> Result<String, CatalogError> {
    let pages = load_chapter_pages(provider, manga_ref, None, chapter_remote_id).await?;

    pages
        .page_paths
        .get(page_index)
        .cloned()
        .ok_or_else(|| CatalogError::NotFound {
            provider: provider.provider_id(),
            resource: format!(
                "manga/{}/chapter/{chapter_remote_id}/page/{page_index}",
                manga_ref.remote_id
            ),
        })
}

async fn resolve_manga_source_id(
    provider: &dyn CatalogProvider,
    manga_ref: &RemoteMangaRef,
) -> Result<String, CatalogError> {
    let provider_id = provider.provider_id();
    let source_key = manga_source_cache_key(provider_id, &manga_ref.remote_id);

    if let Some(source_id) = read_cache::<String>(&source_key).await {
        return Ok(source_id);
    }

    let manga = provider.get_manga(manga_ref).await?;
    write_cache(&source_key, &manga.source_external_id).await;

    Ok(manga.source_external_id)
}

async fn read_cache<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    match cache::get::<T>(key).await {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(cache.key = key, error = %error, "Failed to read reader cache");
            None
        }
    }
}

async fn write_cache<T: serde::Serialize + Sync>(key: &str, value: &T) {
    if let Err(error) = cache::put(key, value, CACHE_TTL_MINUTES.minutes()).await {
        tracing::warn!(cache.key = key, error = %error, "Failed to write reader cache");
    }
}
