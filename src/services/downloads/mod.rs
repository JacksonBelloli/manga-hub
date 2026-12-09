use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use laravel::cache;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::stream::{self, StreamExt, TryStreamExt};
use laravel::task;
use laravel::time::Timestamp;
use tokio::io::AsyncWriteExt;

use crate::actions::library::ensure_source_and_manga;
use crate::config::downloads::DownloadConfig;
use crate::jobs::DownloadChapterJob;
use crate::models::{Chapter, ChapterDownload, DownloadStatus, Manga, User};
use crate::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, RemoteChapter, RemoteMangaRef,
};
use crate::services::storage::cbz::{CbzBuildRequest, CbzBuilder, ComicInfo};
use crate::services::storage::image_validator::{MAX_PAGE_IMAGE_BYTES, validate_image_file};

const DOWNLOAD_LOCK_MINUTES: i64 = 10;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EnqueueSummary {
    pub queued: usize,
    pub already_completed: usize,
    pub already_active: usize,
    pub skipped_missing: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecoverySummary {
    pub recovered_downloads: usize,
    pub cleaned_temp_dirs: usize,
}

#[derive(Debug, Clone)]
pub enum EnsureDownloadOutcome {
    Ready(ChapterDownload),
    InProgress(ChapterDownload),
    Enqueued(ChapterDownload),
}

pub struct DownloadManager;

impl DownloadManager {
    pub fn chapter_identity_key(
        source_id: u64,
        manga_remote_id: Option<&str>,
        chapter_remote_id: Option<&str>,
        chapter_id: u64,
    ) -> String {
        match (
            manga_remote_id.map(str::trim).filter(|s| !s.is_empty()),
            chapter_remote_id.map(str::trim).filter(|s| !s.is_empty()),
        ) {
            (Some(manga_rid), Some(chapter_rid)) => {
                format!("{source_id}:{manga_rid}:{chapter_rid}")
            }
            _ => format!("id:{chapter_id}"),
        }
    }

    pub fn is_safe_cbz_relative_path(path: &str) -> bool {
        !path.is_empty()
            && !path.starts_with('/')
            && !path.contains("..")
            && !path.contains('\\')
            && path.ends_with(".cbz")
    }

    /// Returns the verified full filesystem path only if the download is Completed
    /// and its CBZ file exists and passes ZIP archive integrity checks.
    pub async fn validate_stored_cbz(download: &ChapterDownload) -> Option<PathBuf> {
        if download.status != DownloadStatus::Completed {
            return None;
        }
        let relative = download.storage_path.as_deref()?;
        if !Self::is_safe_cbz_relative_path(relative) {
            return None;
        }
        let full_path = Self::storage_root().join(relative);
        if CbzBuilder::is_valid_archive(full_path.clone()).await {
            Some(full_path)
        } else {
            None
        }
    }

    /// Syncs chapter metadata for a manga from the catalog provider into PostgreSQL,
    /// using a composite-keyed cache TTL to avoid repeated Suwayomi GraphQL calls during pagination.
    /// Never downloads images or generates CBZ files.
    pub async fn sync_manga_chapters_cached(
        manga: &Manga,
        provider: &dyn CatalogProvider,
        force_refresh: bool,
    ) -> laravel::Result<bool> {
        let Some(manga_remote_id) = manga
            .remote_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Ok(false);
        };

        let cache_key = format!(
            "opds:chapters_sync:{}:{}:{}",
            provider.provider_id(),
            manga.source_id,
            manga_remote_id
        );

        let has_local = Chapter::query()
            .filter(Chapter::manga_id.eq(manga.id))
            .exists()
            .await?;

        if !force_refresh
            && has_local
            && cache::get::<bool>(&cache_key).await?.unwrap_or(false)
        {
            return Ok(false);
        }

        let lock_key = format!("sync:chapters:{}:{}", manga.source_id, manga_remote_id);
        let ttl_minutes = laravel::config()
            .section::<DownloadConfig>()
            .effective_opds_chapters_cache_minutes();

        let synced: Option<bool> = cache::lock(&lock_key, 30.seconds())?
            .get(async || {
                let manga_ref = RemoteMangaRef::new(provider.provider_id(), manga_remote_id);
                let remote_chapters = match provider.list_chapters(&manga_ref).await {
                    Ok(items) => items,
                    Err(error) => {
                        tracing::warn!(
                            manga.id = manga.id,
                            source.id = manga.source_id,
                            error = %error,
                            "Failed to sync chapters from provider; falling back to cached local chapters"
                        );
                        return Ok(false);
                    }
                };

                sync_chapter_rows(manga, &remote_chapters).await?;
                cache::put(&cache_key, true, ttl_minutes.minutes()).await?;
                Ok(true)
            })
            .await?;

        Ok(synced.unwrap_or(false))
    }

    /// Atomically ensures a chapter has a valid CBZ or an active queued generation job.
    /// Reuses valid existing CBZs, deduplicates concurrent requests across users, and allows
    /// retrying failed or corrupted artifacts.
    pub async fn ensure_chapter_download(
        user: &User,
        manga: &Manga,
        chapter: &Chapter,
    ) -> laravel::Result<EnsureDownloadOutcome> {
        let identity = Self::chapter_identity_key(
            manga.source_id,
            manga.remote_id.as_deref(),
            chapter.remote_id.as_deref(),
            chapter.id,
        );
        let enqueue_lock = format!("download:enqueue:{identity}");

        cache::lock(&enqueue_lock, 30.seconds())?
            .block(5.seconds())
            .get(async || {
                let existing =
                    ChapterDownload::first_where(ChapterDownload::chapter_id.eq(chapter.id))
                        .await?;

                match existing {
                    Some(entry) if entry.status == DownloadStatus::Completed => {
                        if Self::validate_stored_cbz(&entry).await.is_some() {
                            return Ok(EnsureDownloadOutcome::Ready(entry));
                        }

                        tracing::warn!(
                            download.id = entry.id,
                            chapter.id = chapter.id,
                            "Existing Completed CBZ is missing or invalid; regenerating"
                        );

                        if let Some(old_path) = entry.storage_path.as_deref() {
                            let _ = remove_stored_artifact(old_path).await;
                        }

                        Self::check_storage_quota().await?;

                        let mut entry = entry;
                        update!(entry {
                            requested_by_user_id: Some(user.id),
                            status: DownloadStatus::Pending,
                            total_pages: chapter.page_count.unwrap_or(0),
                            downloaded_pages: 0,
                            storage_path: None::<String>,
                            file_size_bytes: None::<i64>,
                            error_message: None::<String>,
                            started_at: None::<Timestamp>,
                            completed_at: None::<Timestamp>,
                        })
                        .await?;

                        DownloadChapterJob {
                            download_id: entry.id,
                        }
                        .dispatch()
                        .await?;

                        Ok(EnsureDownloadOutcome::Enqueued(entry))
                    }
                    Some(entry) if entry.status.is_active() => {
                        Ok(EnsureDownloadOutcome::InProgress(entry))
                    }
                    Some(mut entry) => {
                        Self::check_storage_quota().await?;

                        update!(entry {
                            requested_by_user_id: Some(user.id),
                            status: DownloadStatus::Pending,
                            total_pages: chapter.page_count.unwrap_or(0),
                            downloaded_pages: 0,
                            storage_path: None::<String>,
                            file_size_bytes: None::<i64>,
                            error_message: None::<String>,
                            started_at: None::<Timestamp>,
                            completed_at: None::<Timestamp>,
                        })
                        .await?;

                        DownloadChapterJob {
                            download_id: entry.id,
                        }
                        .dispatch()
                        .await?;

                        Ok(EnsureDownloadOutcome::Enqueued(entry))
                    }
                    None => {
                        Self::check_storage_quota().await?;

                        let entry = create!(ChapterDownload {
                            requested_by_user_id: Some(user.id),
                            chapter: chapter,
                            status: DownloadStatus::Pending,
                            total_pages: chapter.page_count.unwrap_or(0),
                            downloaded_pages: 0,
                        })
                        .await?;

                        DownloadChapterJob {
                            download_id: entry.id,
                        }
                        .dispatch()
                        .await?;

                        Ok(EnsureDownloadOutcome::Enqueued(entry))
                    }
                }
            })
            .await
    }

    async fn check_storage_quota() -> laravel::Result<()> {
        let max_bytes = laravel::config()
            .section::<DownloadConfig>()
            .max_storage_bytes();
        if max_bytes > 0 && Self::used_storage_bytes().await? >= max_bytes {
            laravel::abort!(
                422,
                "Limite de armazenamento configurado foi atingido. Exclua downloads antigos para liberar espaço."
            );
        }
        Ok(())
    }
    pub fn storage_root() -> PathBuf {
        let config = laravel::config();
        let configured = PathBuf::from(&config.section::<DownloadConfig>().storage_path);
        if configured.is_absolute() {
            configured
        } else {
            config.app.base_path.join(configured)
        }
    }

    pub fn temp_dir_for(download_id: u64) -> PathBuf {
        Self::storage_root()
            .join("tmp")
            .join(format!("download-{download_id}"))
    }

    pub async fn used_storage_bytes() -> laravel::Result<u64> {
        let completed = ChapterDownload::query()
            .filter(ChapterDownload::status.eq(DownloadStatus::Completed))
            .get()
            .await?;

        let total: u64 = completed
            .into_iter()
            .filter_map(|item| item.file_size_bytes)
            .filter(|&size| size > 0)
            .map(|size| size as u64)
            .sum();

        Ok(total)
    }

    pub async fn enqueue_chapters(
        user: &User,
        provider: &dyn CatalogProvider,
        manga_remote_id: &str,
        chapter_remote_ids: &[String],
    ) -> laravel::Result<EnqueueSummary> {
        let mut summary = EnqueueSummary::default();
        if chapter_remote_ids.is_empty() {
            return Ok(summary);
        }

        let max_bytes = laravel::config()
            .section::<DownloadConfig>()
            .max_storage_bytes();
        if max_bytes > 0 && Self::used_storage_bytes().await? >= max_bytes {
            laravel::abort!(
                422,
                "Limite de armazenamento configurado foi atingido. Exclua downloads antigos para liberar espaço."
            );
        }

        let manga_ref = RemoteMangaRef::new(provider.provider_id(), manga_remote_id);
        let details = match provider.get_manga(&manga_ref).await {
            Ok(details) => details,
            Err(CatalogError::NotFound { .. }) => laravel::abort!(404, "Mangá não encontrado."),
            Err(error) => return Err(error.into()),
        };

        let remote_chapters = provider.list_chapters(&manga_ref).await?;
        let remote_by_id: HashMap<&str, &RemoteChapter> = remote_chapters
            .iter()
            .map(|chapter| (chapter.remote_id.as_str(), chapter))
            .collect();

        let (_source, manga) = ensure_source_and_manga(&details).await?;
        let mut seen = HashSet::new();

        for chapter_remote_id in chapter_remote_ids {
            let trimmed = chapter_remote_id.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_owned()) {
                continue;
            }

            let Some(remote_chapter) = remote_by_id.get(trimmed) else {
                summary.skipped_missing += 1;
                continue;
            };

            let chapter = upsert_chapter(&manga, remote_chapter).await?;
            let existing = ChapterDownload::first_where(ChapterDownload::chapter_id.eq(chapter.id))
                .await?;

            match existing {
                Some(entry) if entry.status == DownloadStatus::Completed => {
                    summary.already_completed += 1;
                }
                Some(entry) if entry.status.is_active() => {
                    summary.already_active += 1;
                }
                Some(mut entry) => {
                    update!(entry {
                        requested_by_user_id: Some(user.id),
                        status: DownloadStatus::Pending,
                        total_pages: remote_chapter.page_count.unwrap_or(0),
                        downloaded_pages: 0,
                        error_message: None::<String>,
                        started_at: None::<Timestamp>,
                        completed_at: None::<Timestamp>,
                    })
                    .await?;

                    DownloadChapterJob {
                        download_id: entry.id,
                    }
                    .dispatch()
                    .await?;
                    summary.queued += 1;
                }
                None => {
                    let entry = create!(ChapterDownload {
                        requested_by_user_id: Some(user.id),
                        chapter: &chapter,
                        status: DownloadStatus::Pending,
                        total_pages: remote_chapter.page_count.unwrap_or(0),
                        downloaded_pages: 0,
                    })
                    .await?;

                    DownloadChapterJob {
                        download_id: entry.id,
                    }
                    .dispatch()
                    .await?;
                    summary.queued += 1;
                }
            }
        }

        Ok(summary)
    }

    pub async fn process_download(
        download_id: u64,
        provider: &dyn CatalogProvider,
    ) -> laravel::Result<()> {
        let Some(initial) = ChapterDownload::query()
            .with(ChapterDownload::chapter.with(Chapter::manga))
            .find(download_id)
            .await?
        else {
            return Ok(());
        };

        let identity = Self::chapter_identity_key(
            initial.chapter.manga.source_id,
            initial.chapter.manga.remote_id.as_deref(),
            initial.chapter.remote_id.as_deref(),
            initial.chapter_id,
        );
        let lock_key = format!("download:chapter:{identity}");
        let acquired: Option<()> = cache::lock(&lock_key, DOWNLOAD_LOCK_MINUTES.minutes())?
            .get(async || Self::run_locked(download_id, provider).await)
            .await?;

        if acquired.is_none() {
            tracing::info!(
                download.id = download_id,
                chapter.id = initial.chapter_id,
                identity = %identity,
                "Skipped duplicate download execution because chapter lock is already held"
            );
        }

        Ok(())
    }

    async fn run_locked(download_id: u64, provider: &dyn CatalogProvider) -> laravel::Result<()> {
        let Some(mut download) = ChapterDownload::query()
            .with(ChapterDownload::chapter.with(Chapter::manga.with(Manga::source)))
            .find(download_id)
            .await?
        else {
            return Ok(());
        };

        if matches!(
            download.status,
            DownloadStatus::Completed | DownloadStatus::Cancelled
        ) {
            return Ok(());
        }

        let config = laravel::config().section::<DownloadConfig>().clone();
        let max_bytes = config.max_storage_bytes();
        if max_bytes > 0 && Self::used_storage_bytes().await? >= max_bytes {
            mark_failed(
                &mut download,
                "Limite de armazenamento configurado atingido.",
            )
            .await?;
            return Ok(());
        }

        let Some(manga_remote_id) = download.chapter.manga.remote_id.clone() else {
            mark_failed(&mut download, "Identificador remoto da obra ausente.").await?;
            return Ok(());
        };
        let Some(chapter_remote_id) = download.chapter.remote_id.clone() else {
            mark_failed(&mut download, "Identificador remoto do capítulo ausente.").await?;
            return Ok(());
        };

        let manga_id = download.chapter.manga_id;
        let chapter_id = download.chapter_id;
        let comic_info = ComicInfo {
            series: download.chapter.manga.title.clone(),
            title: download.chapter.name.clone(),
            chapter_number: download.chapter.chapter_number,
            summary: download.chapter.manga.description.clone(),
            writer: download.chapter.manga.author.clone(),
            penciller: download.chapter.manga.artist.clone(),
            genres: download.chapter.manga.genres.0.clone(),
            web: download.chapter.manga.source_url.clone(),
            language_iso: Some(download.chapter.manga.source.lang.clone()),
            scanlator: download.chapter.scanlator.clone(),
            page_count: 0,
        };
        let next_attempts = download.attempts.saturating_add(1);

        update!(download {
            status: DownloadStatus::Downloading,
            attempts: next_attempts,
            error_message: None::<String>,
            started_at: Some(laravel::now()),
        })
        .await?;

        let temp_dir = Self::temp_dir_for(download_id);
        let outcome = Self::execute_download_steps(
            &mut download,
            provider,
            &manga_remote_id,
            &chapter_remote_id,
            manga_id,
            chapter_id,
            comic_info,
            &temp_dir,
            &config,
        )
        .await;

        cleanup_dir(&temp_dir).await;

        match outcome {
            Ok(DownloadOutcome::Completed {
                storage_path,
                file_size_bytes,
                total_pages,
            }) => {
                if is_cancelled(download_id).await? {
                    let _ = remove_stored_artifact(&storage_path).await;
                    return Ok(());
                }

                update!(download {
                    status: DownloadStatus::Completed,
                    total_pages,
                    downloaded_pages: total_pages,
                    storage_path: Some(storage_path),
                    file_size_bytes: Some(file_size_bytes),
                    error_message: None::<String>,
                    completed_at: Some(laravel::now()),
                })
                .await?;

                tracing::info!(
                    download.id = download_id,
                    chapter.id = chapter_id,
                    bytes = file_size_bytes,
                    pages = total_pages,
                    "Chapter download completed"
                );
            }
            Ok(DownloadOutcome::Cancelled) => {
                tracing::info!(download.id = download_id, "Chapter download cancelled");
            }
            Err(error) => {
                if !is_cancelled(download_id).await? {
                    let message = truncate_message(&error.to_string(), 500);
                    mark_failed(&mut download, &message).await?;
                }
                tracing::warn!(
                    download.id = download_id,
                    chapter.id = chapter_id,
                    error = %error,
                    "Chapter download failed"
                );
            }
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_download_steps(
        download: &mut ChapterDownload,
        provider: &dyn CatalogProvider,
        manga_remote_id: &str,
        chapter_remote_id: &str,
        manga_id: u64,
        chapter_id: u64,
        comic_info: ComicInfo,
        temp_dir: &Path,
        config: &DownloadConfig,
    ) -> laravel::Result<DownloadOutcome> {
        let manga_ref = RemoteMangaRef::new(provider.provider_id(), manga_remote_id);
        let chapter_pages = provider
            .fetch_chapter_pages(&manga_ref, chapter_remote_id)
            .await?;

        if chapter_pages.page_paths.is_empty() {
            return Err(laravel::Error::msg(
                "A fonte não retornou páginas para este capítulo.",
            ));
        }

        let total_pages = i32::try_from(chapter_pages.page_paths.len())
            .map_err(|_| laravel::Error::msg("Número de páginas inválido."))?;

        update!(download {
            total_pages,
            downloaded_pages: 0,
        })
        .await?;

        cleanup_dir(temp_dir).await;
        tokio::fs::create_dir_all(temp_dir).await?;

        let download_id = download.id;
        let completed_counter = Arc::new(AtomicI32::new(0));
        let concurrency = config.effective_page_concurrency();
        let page_timeout = config.page_timeout;
        let max_retries = config.max_retries.max(1);

        let jobs: Vec<(usize, String)> = chapter_pages
            .page_paths
            .into_iter()
            .enumerate()
            .collect();

        let mut results: Vec<laravel::Result<Option<(PathBuf, u64)>>> = Vec::with_capacity(jobs.len());
        let mut page_stream = stream::iter(jobs)
            .map(|(index, page_path)| {
                let temp_dir = temp_dir.to_path_buf();
                let counter = Arc::clone(&completed_counter);

                async move {
                    if is_cancelled(download_id).await? {
                        return Ok(None);
                    }

                    let (path, size) = download_and_validate_page(
                        provider,
                        &page_path,
                        index,
                        &temp_dir,
                        page_timeout,
                        max_retries,
                    )
                    .await?;

                    let done = counter.fetch_add(1, Ordering::SeqCst) + 1;
                    ChapterDownload::query()
                        .filter(
                            ChapterDownload::id.eq(download_id)
                                & ChapterDownload::status.eq(DownloadStatus::Downloading),
                        )
                        .update_values(laravel::db::values! { downloaded_pages: done })
                        .await?;

                    Ok(Some((path, size)))
                }
            })
            .buffered(concurrency);

        while let Some(item) = page_stream.next().await {
            match item {
                Ok(None) => return Ok(DownloadOutcome::Cancelled),
                Ok(Some(file_info)) => results.push(Ok(Some(file_info))),
                Err(error) => return Err(error),
            }
        }

        if is_cancelled(download_id).await? {
            return Ok(DownloadOutcome::Cancelled);
        }

        let mut total_size: u64 = 0;
        let mut ordered_pages = Vec::with_capacity(results.len());
        for entry in results {
            if let Some((path, size)) = entry? {
                total_size = total_size.saturating_add(size);
                ordered_pages.push(path);
            }
        }

        let max_bytes = config.max_storage_bytes();
        if max_bytes > 0 {
            let current_used = Self::used_storage_bytes().await?;
            if current_used.saturating_add(total_size) > max_bytes {
                return Err(laravel::Error::msg(
                    "Limite de armazenamento configurado seria excedido por este capítulo.",
                ));
            }
        }

        let (storage_path, final_size) =
            finalize_chapter_artifact(ordered_pages, manga_id, chapter_id, comic_info).await?;

        if max_bytes > 0 {
            let current_used = Self::used_storage_bytes().await?;
            if current_used.saturating_add(final_size) > max_bytes {
                let _ = remove_stored_artifact(&storage_path).await;
                return Err(laravel::Error::msg(
                    "Limite de armazenamento configurado seria excedido por este capítulo.",
                ));
            }
        }

        Ok(DownloadOutcome::Completed {
            storage_path,
            file_size_bytes: i64::try_from(final_size).unwrap_or(i64::MAX),
            total_pages,
        })
    }

    pub async fn cancel(mut download: ChapterDownload) -> laravel::Result<ChapterDownload> {
        if !download.status.is_active() {
            return Ok(download);
        }

        let was_pending = download.status == DownloadStatus::Pending;
        update!(download {
            status: DownloadStatus::Cancelled,
            error_message: None::<String>,
        })
        .await?;

        if was_pending {
            cleanup_dir(&Self::temp_dir_for(download.id)).await;
        }

        Ok(download)
    }

    pub async fn retry(
        user: &User,
        mut download: ChapterDownload,
    ) -> laravel::Result<ChapterDownload> {
        if !download.status.is_retryable() {
            return Ok(download);
        }

        update!(download {
            requested_by_user_id: Some(user.id),
            status: DownloadStatus::Pending,
            downloaded_pages: 0,
            error_message: None::<String>,
            started_at: None::<Timestamp>,
            completed_at: None::<Timestamp>,
        })
        .await?;

        DownloadChapterJob {
            download_id: download.id,
        }
        .dispatch()
        .await?;

        Ok(download)
    }

    pub async fn delete_artifact(download: ChapterDownload) -> laravel::Result<()> {
        let download_id = download.id;
        let storage_path = download.storage_path.clone();

        download.delete().await?;
        cleanup_dir(&Self::temp_dir_for(download_id)).await;

        if let Some(relative_path) = storage_path {
            remove_stored_artifact(&relative_path).await?;
        }

        Ok(())
    }

    pub async fn recover_stale_downloads() -> laravel::Result<RecoverySummary> {
        let stale_minutes = laravel::config()
            .section::<DownloadConfig>()
            .stale_minutes
            .max(1);
        let cutoff = laravel::now() - (stale_minutes as i64).minutes();

        let stuck = ChapterDownload::query()
            .filter(
                ChapterDownload::status.eq(DownloadStatus::Downloading)
                    & ChapterDownload::updated_at.lt(cutoff),
            )
            .get()
            .await?;

        let mut summary = RecoverySummary::default();

        for mut download in stuck {
            let id = download.id;
            cleanup_dir(&Self::temp_dir_for(id)).await;
            mark_failed(
                &mut download,
                "Download interrompido; pronto para tentar novamente.",
            )
            .await?;
            summary.recovered_downloads += 1;
        }

        let active_ids: HashSet<u64> = ChapterDownload::query()
            .filter(ChapterDownload::status.eq(DownloadStatus::Downloading))
            .pluck(ChapterDownload::id)
            .await?
            .into_iter()
            .collect();

        let tmp_root = Self::storage_root().join("tmp");
        if let Ok(mut entries) = tokio::fs::read_dir(&tmp_root).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name();
                let Some(name_str) = name.to_str() else {
                    continue;
                };
                let Some(id_str) = name_str.strip_prefix("download-") else {
                    continue;
                };
                let Ok(id) = id_str.parse::<u64>() else {
                    continue;
                };

                if !active_ids.contains(&id) {
                    cleanup_dir(&entry.path()).await;
                    summary.cleaned_temp_dirs += 1;
                }
            }
        }

        if active_ids.is_empty() {
            summary.cleaned_temp_dirs += cleanup_orphan_cbz_tmp_files(&Self::storage_root()).await;
        }

        Ok(summary)
    }
}

enum DownloadOutcome {
    Completed {
        storage_path: String,
        file_size_bytes: i64,
        total_pages: i32,
    },
    Cancelled,
}

async fn download_and_validate_page(
    provider: &dyn CatalogProvider,
    page_path: &str,
    page_index: usize,
    temp_dir: &Path,
    timeout: laravel::time::ExactDuration,
    max_retries: u32,
) -> laravel::Result<(PathBuf, u64)> {
    let raw_file = temp_dir.join(format!("{:04}.part", page_index + 1));
    let mut last_error: Option<laravel::Error> = None;

    for attempt in 1..=max_retries {
        let attempt_result = async {
            let image_stream = task::timeout(timeout, provider.fetch_page_image(page_path))
                .await
                .map_err(|_| {
                    laravel::Error::msg(format!(
                        "Timeout ao baixar página {}",
                        page_index + 1
                    ))
                })??;

            write_stream_to_file(image_stream, &raw_file).await?;
            let (format, size) = validate_image_file(&raw_file).await?;

            let final_page_path =
                temp_dir.join(format!("{:04}.{}", page_index + 1, format.extension()));
            tokio::fs::rename(&raw_file, &final_page_path).await?;

            Ok::<_, laravel::Error>((final_page_path, size))
        }
        .await;

        match attempt_result {
            Ok(result) => return Ok(result),
            Err(error) => {
                let _ = tokio::fs::remove_file(&raw_file).await;
                last_error = Some(error);

                if attempt < max_retries {
                    let backoff_ms = 250_u64.saturating_mul(1_u64 << (attempt - 1).min(4));
                    task::sleep((backoff_ms as i64).milliseconds()).await;
                }
            }
        }
    }

    Err(last_error.unwrap_or_else(|| {
        laravel::Error::msg(format!("Falha ao baixar página {}", page_index + 1))
    }))
}

async fn write_stream_to_file(stream: CoverStream, target: &Path) -> laravel::Result<()> {
    let mut file = tokio::fs::File::create(target).await?;
    let mut written: u64 = 0;

    match stream {
        CoverStream::Streamed { response, .. } => {
            let mut chunks = response.chunks();
            while let Some(chunk) = chunks.try_next().await? {
                written = written.saturating_add(chunk.len() as u64);
                if written > MAX_PAGE_IMAGE_BYTES {
                    return Err(laravel::Error::msg(
                        "Página excedeu o tamanho máximo permitido.",
                    ));
                }
                file.write_all(&chunk).await?;
            }
        }
        CoverStream::Bytes { bytes, .. } => {
            if bytes.len() as u64 > MAX_PAGE_IMAGE_BYTES {
                return Err(laravel::Error::msg(
                    "Página excedeu o tamanho máximo permitido.",
                ));
            }
            file.write_all(&bytes).await?;
        }
    }

    file.flush().await?;
    Ok(())
}

async fn finalize_chapter_artifact(
    ordered_pages: Vec<PathBuf>,
    manga_id: u64,
    chapter_id: u64,
    mut comic_info: ComicInfo,
) -> laravel::Result<(String, u64)> {
    comic_info.page_count = ordered_pages.len();

    let relative_path = format!("{manga_id}/chapters/chapter-{chapter_id}.cbz");
    let output_path = DownloadManager::storage_root().join(&relative_path);

    let result = CbzBuilder::build(CbzBuildRequest {
        pages: ordered_pages,
        output_path,
        comic_info,
    })
    .await?;

    Ok((relative_path, result.size_bytes))
}

async fn remove_stored_artifact(relative_path: &str) -> laravel::Result<()> {
    if relative_path.is_empty()
        || relative_path.starts_with('/')
        || relative_path.contains("..")
        || relative_path.contains('\\')
    {
        return Ok(());
    }

    let full_path = DownloadManager::storage_root().join(relative_path);
    match tokio::fs::metadata(&full_path).await {
        Ok(metadata) if metadata.is_dir() => {
            let _ = tokio::fs::remove_dir_all(&full_path).await;
        }
        Ok(_) => {
            let _ = tokio::fs::remove_file(&full_path).await;
        }
        Err(_) => {}
    }

    Ok(())
}

async fn sync_chapter_rows(manga: &Manga, remote_chapters: &[RemoteChapter]) -> laravel::Result<()> {
    let existing_list = Chapter::query()
        .filter(Chapter::manga_id.eq(manga.id))
        .get()
        .await?;

    let mut existing_by_external_id: HashMap<String, Chapter> = existing_list
        .into_iter()
        .map(|chapter| (chapter.external_id.clone(), chapter))
        .collect();

    for remote in remote_chapters {
        let uploaded_at = remote
            .uploaded_at_ms
            .and_then(|ms| Timestamp::from_millisecond(ms).ok());

        match existing_by_external_id.remove(&remote.external_id) {
            Some(mut chapter) => {
                let changed = chapter.remote_id.as_deref() != Some(remote.remote_id.as_str())
                    || chapter.name != remote.name
                    || chapter.chapter_number != remote.chapter_number
                    || chapter.scanlator != remote.scanlator
                    || chapter.source_order != remote.source_order
                    || chapter.page_count != remote.page_count
                    || chapter.uploaded_at != uploaded_at;

                if changed {
                    update!(chapter {
                        remote_id: Some(remote.remote_id.clone()),
                        name: &remote.name,
                        chapter_number: remote.chapter_number,
                        scanlator: remote.scanlator.clone(),
                        source_order: remote.source_order,
                        page_count: remote.page_count,
                        uploaded_at,
                    })
                    .await?;
                }
            }
            None => {
                create!(Chapter {
                    manga: manga,
                    external_id: &remote.external_id,
                    remote_id: Some(remote.remote_id.clone()),
                    name: &remote.name,
                    chapter_number: remote.chapter_number,
                    scanlator: remote.scanlator.clone(),
                    source_order: remote.source_order,
                    page_count: remote.page_count,
                    uploaded_at,
                })
                .await?;
            }
        }
    }

    Ok(())
}

async fn upsert_chapter(manga: &Manga, remote: &RemoteChapter) -> laravel::Result<Chapter> {
    let existing = Chapter::first_where(
        Chapter::manga_id.eq(manga.id) & Chapter::external_id.eq(&remote.external_id),
    )
    .await?;

    let uploaded_at = remote
        .uploaded_at_ms
        .and_then(|ms| Timestamp::from_millisecond(ms).ok());

    match existing {
        Some(mut chapter) => {
            update!(chapter {
                remote_id: Some(remote.remote_id.clone()),
                name: &remote.name,
                chapter_number: remote.chapter_number,
                scanlator: remote.scanlator.clone(),
                source_order: remote.source_order,
                page_count: remote.page_count,
                uploaded_at,
            })
            .await?;
            Ok(chapter)
        }
        None => {
            create!(Chapter {
                manga: manga,
                external_id: &remote.external_id,
                remote_id: Some(remote.remote_id.clone()),
                name: &remote.name,
                chapter_number: remote.chapter_number,
                scanlator: remote.scanlator.clone(),
                source_order: remote.source_order,
                page_count: remote.page_count,
                uploaded_at,
            })
            .await
        }
    }
}

async fn is_cancelled(download_id: u64) -> laravel::Result<bool> {
    let status = ChapterDownload::find(download_id)
        .await?
        .map(|entry| entry.status);

    Ok(matches!(status, None | Some(DownloadStatus::Cancelled)))
}

async fn mark_failed(download: &mut ChapterDownload, message: &str) -> laravel::Result<()> {
    update!(download {
        status: DownloadStatus::Failed,
        error_message: Some(message.to_owned()),
    })
    .await?;

    Ok(())
}

async fn cleanup_dir(path: &Path) {
    let _ = tokio::fs::remove_dir_all(path).await;
}

async fn cleanup_orphan_cbz_tmp_files(storage_root: &Path) -> usize {
    let mut removed = 0;
    let Ok(mut manga_dirs) = tokio::fs::read_dir(storage_root).await else {
        return 0;
    };

    while let Ok(Some(manga_entry)) = manga_dirs.next_entry().await {
        let chapters_dir = manga_entry.path().join("chapters");
        let Ok(mut chapter_files) = tokio::fs::read_dir(&chapters_dir).await else {
            continue;
        };

        while let Ok(Some(file_entry)) = chapter_files.next_entry().await {
            let name = file_entry.file_name();
            if name.to_str().is_some_and(|s| s.ends_with(".cbz.tmp"))
                && tokio::fs::remove_file(file_entry.path()).await.is_ok()
            {
                removed += 1;
            }
        }
    }

    removed
}

fn truncate_message(text: &str, max_chars: usize) -> String {
    text.trim().chars().take(max_chars).collect()
}
