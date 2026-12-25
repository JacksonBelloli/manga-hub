use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::config::releases::ReleasesConfig;
use crate::models::{
    Chapter, ChapterDownload, DownloadStatus, LibraryEntry, Manga, TrackingStatus, User,
};
use crate::services::releases::{
    AcquisitionHistory, DiscoveryService, PendingReleaseChapter, ReleaseMangaGroup, ReleasesQuery,
    TrackingMangaOverview,
};

#[laravel::query]
#[derive(Serialize)]
pub struct ReleasesFilters {
    pub filter: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleasesSummaryView {
    total_library_count: usize,
    tracked_count: usize,
    disabled_count: usize,
    unconfigured_count: usize,
    failed_count: usize,
    updated_manga_count: usize,
    pending_chapters_count: usize,
    last_checked_at: Option<String>,
    check_interval_minutes: u64,
    releases_enabled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseChapterOptionView {
    id: u64,
    name: String,
    chapter_number: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingReleaseChapterView {
    chapter_id: u64,
    remote_id: Option<String>,
    name: String,
    chapter_number: Option<f64>,
    scanlator: Option<String>,
    page_count: Option<i32>,
    release_at: String,
    cbz_ready: bool,
    download_id: Option<u64>,
    download_status: Option<DownloadStatus>,
    file_size_bytes: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseMangaGroupView {
    entry_id: u64,
    manga_id: u64,
    manga_remote_id: Option<String>,
    title: String,
    cover_url: Option<String>,
    source_name: String,
    tracking_status: TrackingStatus,
    tracking_enabled: bool,
    tracking_initialized: bool,
    baseline_chapter_id: Option<u64>,
    baseline_chapter_name: Option<String>,
    last_acquired_chapter_name: Option<String>,
    last_acquired_at: Option<String>,
    latest_available_chapter_name: Option<String>,
    suggested_baseline_chapter_id: Option<u64>,
    suggested_baseline_chapter_name: Option<String>,
    pending_count: usize,
    last_checked_at: Option<String>,
    last_successful_check_at: Option<String>,
    next_check_at: Option<String>,
    consecutive_failures: i32,
    last_error: Option<String>,
    available_chapters: Vec<ReleaseChapterOptionView>,
    pending_chapters: Vec<PendingReleaseChapterView>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<ReleasesFilters>,
) -> laravel::Result<Page> {
    let overview = ReleasesQuery::user_overview(user.id).await?;
    let cfg = laravel::config().section::<ReleasesConfig>().clone();

    let summary = ReleasesSummaryView {
        total_library_count: overview.total_library_count,
        tracked_count: overview.tracked_count,
        disabled_count: overview.disabled_count,
        unconfigured_count: overview.unconfigured_count,
        failed_count: overview.failed_count,
        updated_manga_count: overview.updated_manga_count,
        pending_chapters_count: overview.pending_chapters_count,
        last_checked_at: overview.last_checked_at.map(|ts| ts.to_string()),
        check_interval_minutes: cfg.effective_interval_minutes(),
        releases_enabled: cfg.enabled,
    };

    let mut download_id_by_chapter = std::collections::HashMap::new();
    let pending_chapter_ids: Vec<u64> = overview
        .groups
        .iter()
        .flat_map(|g| g.pending_chapters.iter().map(|p| p.chapter.id))
        .collect();
    if !pending_chapter_ids.is_empty() {
        let downloads = ChapterDownload::query()
            .filter(ChapterDownload::chapter_id.is_in(&pending_chapter_ids))
            .get()
            .await?;
        for dl in downloads {
            download_id_by_chapter.insert(dl.chapter_id, dl.id);
        }
    }

    let filter_mode = filters.filter.as_deref().unwrap_or("all");

    let mut pending_by_manga: std::collections::HashMap<u64, &ReleaseMangaGroup> =
        std::collections::HashMap::new();
    for group in &overview.groups {
        pending_by_manga.insert(group.manga.id, group);
    }

    let items: Vec<ReleaseMangaGroupView> = overview
        .all_mangas
        .iter()
        .filter(|item| match filter_mode {
            "updated" => item.pending_count > 0,
            "unconfigured" => item.entry.tracking_enabled && item.entry.tracking_initialized_at.is_none(),
            "failed" => {
                item.entry.tracking_enabled
                    && item
                        .update_state
                        .as_ref()
                        .is_some_and(|s| s.consecutive_failures > 0)
            }
            "disabled" => !item.entry.tracking_enabled,
            _ => {
                item.pending_count > 0
                    || (item.entry.tracking_enabled && item.entry.tracking_initialized_at.is_none())
                    || item
                        .update_state
                        .as_ref()
                        .is_some_and(|s| s.consecutive_failures > 0)
            }
        })
        .map(|item| {
            let pending = pending_by_manga
                .get(&item.manga.id)
                .map(|g| g.pending_chapters.as_slice())
                .unwrap_or(&[]);
            build_group_view(item, pending, &download_id_by_chapter)
        })
        .collect();

    Ok(inertia::render(
        "Releases/Index",
        props! {
            summary,
            items,
            filters,
        },
    ))
}

pub async fn refresh_all(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    let summary = DiscoveryService::enqueue_manual_user_refresh(user.id).await?;

    let message = if summary.enqueued > 0 {
        format!(
            "Verificação enfileirada para {} mangá(s).",
            summary.enqueued
        )
    } else if summary.skipped_already_queued > 0 {
        "Os mangás acompanhados já estão na fila de verificação.".to_owned()
    } else {
        "Nenhum mangá com acompanhamento ativo para verificar.".to_owned()
    };

    inertia::flash("toast", message)?;
    Ok(Redirect::back())
}

pub async fn refresh_manga(
    Authenticated(user): Authenticated<User>,
    manga: Manga,
) -> laravel::Result<Redirect> {
    let in_library = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga.id))
        .exists()
        .await?;

    if !in_library {
        laravel::abort!(404);
    }

    let enqueued = DiscoveryService::enqueue_manual_manga_refresh(manga.id).await?;
    let message = if enqueued {
        format!("Verificação de \"{}\" adicionada à fila.", manga.title)
    } else {
        format!("\"{}\" já está na fila de verificação.", manga.title)
    };

    inertia::flash("toast", message)?;
    Ok(Redirect::back())
}

pub async fn restore_chapter(
    Authenticated(user): Authenticated<User>,
    chapter: Chapter,
) -> laravel::Result<Redirect> {
    let in_library = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(chapter.manga_id))
        .exists()
        .await?;

    if !in_library {
        laravel::abort!(404);
    }

    if AcquisitionHistory::restore_to_releases(user.id, chapter.id).await? {
        inertia::flash(
            "toast",
            format!("\"{}\" restaurado para a lista de releases.", chapter.name),
        )?;
    }

    Ok(Redirect::back())
}

fn build_group_view(
    item: &TrackingMangaOverview,
    pending: &[PendingReleaseChapter],
    download_id_by_chapter: &std::collections::HashMap<u64, u64>,
) -> ReleaseMangaGroupView {
    let available_chapters = item
        .available_chapters
        .iter()
        .rev()
        .take(300)
        .map(|ch| ReleaseChapterOptionView {
            id: ch.id,
            name: ch.name.clone(),
            chapter_number: ch.chapter_number,
        })
        .collect();

    let pending_chapters = pending
        .iter()
        .map(|p| PendingReleaseChapterView {
            chapter_id: p.chapter.id,
            remote_id: p.chapter.remote_id.clone(),
            name: p.chapter.name.clone(),
            chapter_number: p.chapter.chapter_number,
            scanlator: p.chapter.scanlator.clone(),
            page_count: p.chapter.page_count,
            release_at: p.release_timestamp.to_string(),
            cbz_ready: p.cbz_ready,
            download_id: download_id_by_chapter.get(&p.chapter.id).copied(),
            download_status: p.download_status,
            file_size_bytes: p.file_size_bytes,
        })
        .collect();

    ReleaseMangaGroupView {
        entry_id: item.entry.id,
        manga_id: item.manga.id,
        manga_remote_id: item.manga.remote_id.clone(),
        title: item.manga.title.clone(),
        cover_url: item.manga.cover_url.clone(),
        source_name: item.source.name.clone(),
        tracking_status: item.entry.tracking_status,
        tracking_enabled: item.entry.tracking_enabled,
        tracking_initialized: item.entry.tracking_initialized_at.is_some(),
        baseline_chapter_id: item.entry.tracking_baseline_chapter_id,
        baseline_chapter_name: item.baseline_chapter.as_ref().map(|c| c.name.clone()),
        last_acquired_chapter_name: item.last_acquired_chapter.as_ref().map(|c| c.name.clone()),
        last_acquired_at: item.last_acquired_at.map(|ts| ts.to_string()),
        latest_available_chapter_name: item.latest_available_chapter.as_ref().map(|c| c.name.clone()),
        suggested_baseline_chapter_id: item.suggested_baseline_chapter.as_ref().map(|c| c.id),
        suggested_baseline_chapter_name: item
            .suggested_baseline_chapter
            .as_ref()
            .map(|c| c.name.clone()),
        pending_count: item.pending_count,
        last_checked_at: item
            .update_state
            .as_ref()
            .and_then(|s| s.last_checked_at)
            .map(|ts| ts.to_string()),
        last_successful_check_at: item
            .update_state
            .as_ref()
            .and_then(|s| s.last_successful_check_at)
            .map(|ts| ts.to_string()),
        next_check_at: item
            .update_state
            .as_ref()
            .and_then(|s| s.next_check_at)
            .map(|ts| ts.to_string()),
        consecutive_failures: item
            .update_state
            .as_ref()
            .map(|s| s.consecutive_failures)
            .unwrap_or(0),
        last_error: item
            .update_state
            .as_ref()
            .and_then(|s| s.last_error.clone()),
        available_chapters,
        pending_chapters,
    }
}
