use std::collections::{HashMap, HashSet};

use laravel::cache;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::config::downloads::DownloadConfig;
use crate::config::releases::ReleasesConfig;
use crate::jobs::RefreshMangaChaptersJob;
use crate::models::{Chapter, LibraryEntry, Manga, MangaUpdateState};
use crate::services::catalog::{CatalogProvider, RemoteChapter, RemoteMangaRef};

const QUEUED_FLAG_MINUTES: i64 = 10;
const REFRESH_LOCK_MINUTES: i64 = 5;
const MAX_BACKOFF_HOURS: i64 = 24;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DispatchSummary {
    pub eligible_mangas: usize,
    pub enqueued: usize,
    pub skipped_already_queued: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    Updated {
        total_chapters: usize,
        newly_discovered: usize,
    },
    Failed {
        reason: String,
    },
    SkippedLocked,
}

pub struct DiscoveryService;

impl DiscoveryService {
    pub async fn dispatch_due_updates() -> laravel::Result<DispatchSummary> {
        let releases_cfg = laravel::config().section::<ReleasesConfig>().clone();
        if !releases_cfg.enabled {
            return Ok(DispatchSummary::default());
        }

        let tracked_manga_ids: Vec<u64> = LibraryEntry::query()
            .filter(LibraryEntry::tracking_enabled.eq(true))
            .pluck(LibraryEntry::manga_id)
            .await?;

        let unique_manga_ids: Vec<u64> = tracked_manga_ids
            .into_iter()
            .collect::<HashSet<u64>>()
            .into_iter()
            .collect();

        if unique_manga_ids.is_empty() {
            return Ok(DispatchSummary::default());
        }

        let states = MangaUpdateState::query()
            .filter(MangaUpdateState::manga_id.is_in(&unique_manga_ids))
            .get()
            .await?;
        let state_by_manga: HashMap<u64, MangaUpdateState> = states
            .into_iter()
            .map(|state| (state.manga_id, state))
            .collect();

        let now = laravel::now().timestamp();
        let mut due_manga_ids = Vec::new();
        for manga_id in unique_manga_ids {
            let is_due = match state_by_manga.get(&manga_id) {
                None => true,
                Some(state) => state
                    .next_check_at
                    .is_none_or(|next_check| next_check <= now),
            };
            if is_due {
                due_manga_ids.push(manga_id);
            }
        }

        due_manga_ids.sort_unstable();

        let max_stagger = releases_cfg.effective_max_stagger_seconds();
        let mut summary = DispatchSummary {
            eligible_mangas: due_manga_ids.len(),
            ..Default::default()
        };

        for (index, manga_id) in due_manga_ids.into_iter().enumerate() {
            let queued_key = queued_cache_key(manga_id);
            if !cache::add(&queued_key, true, QUEUED_FLAG_MINUTES.minutes()).await? {
                summary.skipped_already_queued += 1;
                continue;
            }

            let delay_seconds = if max_stagger == 0 {
                0
            } else {
                ((index as u64) * 2).min(max_stagger)
            };

            let pending = RefreshMangaChaptersJob { manga_id };
            if delay_seconds > 0 {
                pending
                    .dispatch()
                    .delay((delay_seconds as i64).seconds())
                    .await?;
            } else {
                pending.dispatch().await?;
            }

            summary.enqueued += 1;
        }

        Ok(summary)
    }

    pub async fn enqueue_manual_manga_refresh(manga_id: u64) -> laravel::Result<bool> {
        let queued_key = queued_cache_key(manga_id);
        if !cache::add(&queued_key, true, QUEUED_FLAG_MINUTES.minutes()).await? {
            return Ok(false);
        }

        RefreshMangaChaptersJob { manga_id }.dispatch().await?;
        Ok(true)
    }

    pub async fn enqueue_manual_user_refresh(user_id: u64) -> laravel::Result<DispatchSummary> {
        let tracked_manga_ids: Vec<u64> = LibraryEntry::query()
            .filter(
                LibraryEntry::user_id.eq(user_id) & LibraryEntry::tracking_enabled.eq(true),
            )
            .pluck(LibraryEntry::manga_id)
            .await?;

        let mut unique_ids: Vec<u64> = tracked_manga_ids
            .into_iter()
            .collect::<HashSet<u64>>()
            .into_iter()
            .collect();
        unique_ids.sort_unstable();

        let mut summary = DispatchSummary {
            eligible_mangas: unique_ids.len(),
            ..Default::default()
        };

        for manga_id in unique_ids {
            if Self::enqueue_manual_manga_refresh(manga_id).await? {
                summary.enqueued += 1;
            } else {
                summary.skipped_already_queued += 1;
            }
        }

        Ok(summary)
    }

    pub async fn refresh_manga(
        manga_id: u64,
        provider: &dyn CatalogProvider,
    ) -> laravel::Result<RefreshOutcome> {
        let lock_key = format!("updates:manga:{manga_id}");
        let outcome: Option<RefreshOutcome> = cache::lock(&lock_key, REFRESH_LOCK_MINUTES.minutes())?
            .get(async || Self::refresh_manga_locked(manga_id, provider).await)
            .await?;

        let _ = cache::forget(&queued_cache_key(manga_id)).await;

        Ok(outcome.unwrap_or(RefreshOutcome::SkippedLocked))
    }

    async fn refresh_manga_locked(
        manga_id: u64,
        provider: &dyn CatalogProvider,
    ) -> laravel::Result<RefreshOutcome> {
        let Some(manga) = Manga::find(manga_id).await? else {
            return Ok(RefreshOutcome::Failed {
                reason: "Mangá não encontrado.".to_owned(),
            });
        };

        let Some(remote_id) = manga
            .remote_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            let reason = "Identificador remoto da obra ausente.".to_owned();
            record_failure(manga_id, &reason).await?;
            return Ok(RefreshOutcome::Failed { reason });
        };

        let manga_ref = RemoteMangaRef::new(provider.provider_id(), remote_id);
        let remote_chapters = match provider.list_chapters(&manga_ref).await {
            Ok(chapters) => chapters,
            Err(error) => {
                let reason = sanitize_error_message(&error.to_string());
                tracing::warn!(
                    manga.id = manga_id,
                    source.id = manga.source_id,
                    error = %reason,
                    "Failed to refresh chapters for manga"
                );
                record_failure(manga_id, &reason).await?;
                return Ok(RefreshOutcome::Failed { reason });
            }
        };

        if remote_chapters.is_empty() {
            let has_existing = Chapter::query()
                .filter(Chapter::manga_id.eq(manga_id))
                .exists()
                .await?;
            if has_existing {
                let reason =
                    "A fonte retornou lista vazia; capítulos conhecidos foram preservados."
                        .to_owned();
                record_failure(manga_id, &reason).await?;
                return Ok(RefreshOutcome::Failed { reason });
            }
        }

        let newly_discovered = sync_chapters_preserving_discovery(&manga, &remote_chapters).await?;
        record_success(manga_id).await?;

        let cache_key = format!(
            "opds:chapters_sync:{}:{}:{}",
            provider.provider_id(),
            manga.source_id,
            remote_id
        );
        let ttl_minutes = laravel::config()
            .section::<DownloadConfig>()
            .effective_opds_chapters_cache_minutes();
        let _ = cache::put(&cache_key, true, ttl_minutes.minutes()).await;

        tracing::info!(
            manga.id = manga_id,
            total = remote_chapters.len(),
            newly_discovered,
            "Refreshed manga chapters"
        );

        Ok(RefreshOutcome::Updated {
            total_chapters: remote_chapters.len(),
            newly_discovered,
        })
    }
}

pub async fn sync_chapters_preserving_discovery(
    manga: &Manga,
    remote_chapters: &[RemoteChapter],
) -> laravel::Result<usize> {
    let existing_list = Chapter::query()
        .filter(Chapter::manga_id.eq(manga.id))
        .get()
        .await?;

    let mut existing_by_external_id: HashMap<String, Chapter> = existing_list
        .into_iter()
        .map(|chapter| (chapter.external_id.clone(), chapter))
        .collect();

    let now = laravel::now();
    let mut newly_discovered = 0usize;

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
                    || chapter.uploaded_at != uploaded_at
                    || !chapter.is_available;

                if changed {
                    update!(chapter {
                        remote_id: Some(remote.remote_id.clone()),
                        name: &remote.name,
                        chapter_number: remote.chapter_number,
                        scanlator: remote.scanlator.clone(),
                        source_order: remote.source_order,
                        page_count: remote.page_count,
                        uploaded_at,
                        is_available: true,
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
                    discovered_at: now.clone(),
                    is_available: true,
                })
                .await?;
                newly_discovered += 1;
            }
        }
    }

    Ok(newly_discovered)
}

async fn record_success(manga_id: u64) -> laravel::Result<()> {
    let now = laravel::now();
    let interval_minutes = laravel::config()
        .section::<ReleasesConfig>()
        .effective_interval_minutes() as i64;
    let next_check = &now + interval_minutes.minutes();

    match MangaUpdateState::first_where(MangaUpdateState::manga_id.eq(manga_id)).await? {
        Some(mut state) => {
            update!(state {
                last_checked_at: Some(now.clone()),
                last_successful_check_at: Some(now),
                next_check_at: Some(next_check),
                consecutive_failures: 0,
                last_error: None::<String>,
            })
            .await?;
        }
        None => {
            create!(MangaUpdateState {
                manga_id,
                last_checked_at: Some(now.clone()),
                last_successful_check_at: Some(now),
                next_check_at: Some(next_check),
                consecutive_failures: 0,
                last_error: None::<String>,
            })
            .await?;
        }
    }

    Ok(())
}

async fn record_failure(manga_id: u64, reason: &str) -> laravel::Result<()> {
    let now = laravel::now();
    let base_minutes = laravel::config()
        .section::<ReleasesConfig>()
        .effective_interval_minutes() as i64;

    match MangaUpdateState::first_where(MangaUpdateState::manga_id.eq(manga_id)).await? {
        Some(mut state) => {
            let next_failures = state.consecutive_failures.saturating_add(1);
            let backoff_minutes = compute_backoff_minutes(base_minutes, next_failures);
            let next_check = &now + backoff_minutes.minutes();

            update!(state {
                last_checked_at: Some(now),
                next_check_at: Some(next_check),
                consecutive_failures: next_failures,
                last_error: Some(reason.to_owned()),
            })
            .await?;
        }
        None => {
            let next_check = &now + base_minutes.minutes();
            create!(MangaUpdateState {
                manga_id,
                last_checked_at: Some(now),
                next_check_at: Some(next_check),
                consecutive_failures: 1,
                last_error: Some(reason.to_owned()),
            })
            .await?;
        }
    }

    Ok(())
}

fn compute_backoff_minutes(base_minutes: i64, failures: i32) -> i64 {
    let exp = (failures.saturating_sub(1) as u32).min(5);
    let max_minutes = MAX_BACKOFF_HOURS * 60;
    base_minutes
        .saturating_mul(1_i64 << exp)
        .min(max_minutes)
        .max(5)
}

fn queued_cache_key(manga_id: u64) -> String {
    format!("updates:queued:{manga_id}")
}

fn sanitize_error_message(raw: &str) -> String {
    raw.trim().chars().take(400).collect()
}
