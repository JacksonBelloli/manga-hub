use std::collections::HashSet;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::config::downloads::DownloadConfig;
use crate::models::{
    Chapter, ChapterDownload, ChapterDownloadPolicy, DownloadStatus, LibraryEntry, Manga, User,
};
use crate::services::catalog::CatalogProvider;
use crate::services::downloads::DownloadManager;

#[laravel::query]
#[derive(Serialize)]
pub struct DownloadFilters {
    pub status: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EnqueueDownloadsInput {
    #[validate(required, max_length(128))]
    pub manga_remote_id: String,
    #[validate(required, min_items(1), max_items(100), each(required, max_length(128)))]
    pub chapter_remote_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadItemView {
    id: u64,
    chapter_id: u64,
    chapter_remote_id: Option<String>,
    chapter_name: String,
    chapter_number: Option<f64>,
    manga_id: u64,
    manga_remote_id: Option<String>,
    manga_title: String,
    manga_cover_url: Option<String>,
    source_name: String,
    status: DownloadStatus,
    total_pages: i32,
    downloaded_pages: i32,
    file_size_bytes: Option<i64>,
    attempts: i32,
    error_message: Option<String>,
    completed_at: Option<String>,
    updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadCounts {
    all: usize,
    active: usize,
    completed: usize,
    failed: usize,
    cancelled: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageUsageView {
    used_bytes: u64,
    max_bytes: u64,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<DownloadFilters>,
) -> laravel::Result<Page> {
    let library_manga_ids: HashSet<u64> = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .pluck(LibraryEntry::manga_id)
        .await?
        .into_iter()
        .collect();

    let all_downloads = ChapterDownload::query()
        .with(ChapterDownload::chapter.with(Chapter::manga.with(Manga::source)))
        .order_by(ChapterDownload::updated_at.desc())
        .order_by(ChapterDownload::id.desc())
        .get()
        .await?;

    let visible: Vec<ChapterDownload> = all_downloads
        .into_iter()
        .filter(|download| {
            download.requested_by_user_id == Some(user.id)
                || library_manga_ids.contains(&download.chapter.manga_id)
        })
        .collect();

    let mut counts = DownloadCounts {
        all: visible.len(),
        active: 0,
        completed: 0,
        failed: 0,
        cancelled: 0,
    };

    for entry in &visible {
        match entry.status {
            DownloadStatus::Pending | DownloadStatus::Downloading => counts.active += 1,
            DownloadStatus::Completed => counts.completed += 1,
            DownloadStatus::Failed => counts.failed += 1,
            DownloadStatus::Cancelled => counts.cancelled += 1,
        }
    }

    let status_filter = filters.status.as_deref().unwrap_or("all");

    let downloads: Vec<DownloadItemView> = visible
        .into_iter()
        .filter(|entry| match status_filter {
            "active" => entry.status.is_active(),
            "completed" => entry.status == DownloadStatus::Completed,
            "failed" => entry.status == DownloadStatus::Failed,
            "cancelled" => entry.status == DownloadStatus::Cancelled,
            _ => true,
        })
        .map(|entry| DownloadItemView {
            id: entry.id,
            chapter_id: entry.chapter_id,
            chapter_remote_id: entry.chapter.remote_id.clone(),
            chapter_name: entry.chapter.name.clone(),
            chapter_number: entry.chapter.chapter_number,
            manga_id: entry.chapter.manga_id,
            manga_remote_id: entry.chapter.manga.remote_id.clone(),
            manga_title: entry.chapter.manga.title.clone(),
            manga_cover_url: entry.chapter.manga.cover_url.clone(),
            source_name: entry.chapter.manga.source.name.clone(),
            status: entry.status,
            total_pages: entry.total_pages,
            downloaded_pages: entry.downloaded_pages,
            file_size_bytes: entry.file_size_bytes,
            attempts: entry.attempts,
            error_message: entry.error_message.clone(),
            completed_at: entry.completed_at.map(|ts| ts.to_string()),
            updated_at: entry.updated_at.to_string(),
        })
        .collect();

    let used_bytes = DownloadManager::used_storage_bytes().await?;
    let max_bytes = laravel::config()
        .section::<DownloadConfig>()
        .max_storage_bytes();

    Ok(inertia::render(
        "Downloads/Index",
        props! {
            downloads,
            counts,
            filters,
            storageUsage => StorageUsageView { used_bytes, max_bytes },
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    provider: Inject<dyn CatalogProvider>,
    Valid(input): Valid<EnqueueDownloadsInput>,
) -> laravel::Result<Redirect> {
    let summary = DownloadManager::enqueue_chapters(
        &user,
        &*provider,
        &input.manga_remote_id,
        &input.chapter_remote_ids,
    )
    .await?;

    let message = if summary.queued > 0 {
        format!(
            "{} {} adicionado(s) à fila de download.",
            summary.queued,
            if summary.queued == 1 {
                "capítulo"
            } else {
                "capítulos"
            }
        )
    } else if summary.already_active > 0 {
        "Download já está na fila ou em andamento.".to_owned()
    } else if summary.already_completed > 0 {
        "Os capítulos selecionados já foram baixados.".to_owned()
    } else {
        "Nenhum capítulo válido encontrado para download.".to_owned()
    };

    inertia::flash("toast", message)?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    chapter_download: ChapterDownload,
) -> laravel::Result<Redirect> {
    user.authorize(ChapterDownloadPolicy::manage, &chapter_download)
        .await?;

    DownloadManager::delete_artifact(chapter_download).await?;
    inertia::flash("toast", "Download removido.")?;

    Ok(Redirect::back())
}
