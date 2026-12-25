use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use laravel::model::Relation;
use laravel::time::Timestamp;

use crate::models::{
    Chapter, ChapterDownload, DownloadStatus, LibraryEntry, Manga, MangaUpdateState, Source,
    UserChapterDownload,
};
use crate::services::downloads::DownloadManager;

#[derive(Debug, Clone)]
pub struct PendingReleaseChapter {
    pub chapter: Chapter,
    pub cbz_ready: bool,
    pub download_status: Option<DownloadStatus>,
    pub file_size_bytes: Option<i64>,
    pub release_timestamp: Timestamp,
}

#[derive(Debug, Clone)]
pub struct ReleaseMangaGroup {
    pub entry: LibraryEntry,
    pub manga: Manga,
    pub source: Source,
    pub update_state: Option<MangaUpdateState>,
    pub baseline_chapter: Option<Chapter>,
    pub last_acquired_chapter: Option<Chapter>,
    pub last_acquired_at: Option<Timestamp>,
    pub latest_available_chapter: Option<Chapter>,
    pub suggested_baseline_chapter: Option<Chapter>,
    pub pending_chapters: Vec<PendingReleaseChapter>,
    pub latest_release_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct TrackingMangaOverview {
    pub entry: LibraryEntry,
    pub manga: Manga,
    pub source: Source,
    pub update_state: Option<MangaUpdateState>,
    pub baseline_chapter: Option<Chapter>,
    pub last_acquired_chapter: Option<Chapter>,
    pub last_acquired_at: Option<Timestamp>,
    pub latest_available_chapter: Option<Chapter>,
    pub suggested_baseline_chapter: Option<Chapter>,
    pub available_chapters: Vec<Chapter>,
    pub pending_count: usize,
    pub latest_release_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct UserReleasesOverview {
    pub total_library_count: usize,
    pub tracked_count: usize,
    pub disabled_count: usize,
    pub unconfigured_count: usize,
    pub failed_count: usize,
    pub updated_manga_count: usize,
    pub pending_chapters_count: usize,
    pub last_checked_at: Option<Timestamp>,
    pub groups: Vec<ReleaseMangaGroup>,
    pub all_mangas: Vec<TrackingMangaOverview>,
    pub all_pending_flat: Vec<(usize, usize)>, // (group_index, chapter_index)
}

pub fn compare_chapters_reading_order(a: &Chapter, b: &Chapter) -> Ordering {
    let a_num = a.chapter_number.filter(|n| n.is_finite() && *n >= 0.0);
    let b_num = b.chapter_number.filter(|n| n.is_finite() && *n >= 0.0);

    match (a_num, b_num) {
        (Some(na), Some(nb)) => na
            .total_cmp(&nb)
            .then_with(|| a.source_order.cmp(&b.source_order))
            .then_with(|| a.uploaded_at.cmp(&b.uploaded_at))
            .then_with(|| a.id.cmp(&b.id)),
        _ => a
            .source_order
            .cmp(&b.source_order)
            .then_with(|| a.uploaded_at.cmp(&b.uploaded_at))
            .then_with(|| a.id.cmp(&b.id)),
    }
}

pub fn is_chapter_after_baseline(
    chapter: &Chapter,
    entry: &LibraryEntry,
    baseline_chapter: Option<&Chapter>,
) -> bool {
    if !entry.tracking_enabled || !chapter.is_available {
        return false;
    }

    let Some(initialized_at) = entry.tracking_initialized_at else {
        return false;
    };

    if entry.tracking_baseline_chapter_id.is_none()
        && entry.tracking_baseline_chapter_number.is_none()
        && entry.tracking_baseline_source_order.is_none()
    {
        return true;
    }

    if entry.tracking_baseline_chapter_id == Some(chapter.id) {
        return false;
    }

    let base_num = baseline_chapter
        .and_then(|b| b.chapter_number)
        .or(entry.tracking_baseline_chapter_number)
        .filter(|n| n.is_finite() && *n >= 0.0);
    let base_order = baseline_chapter
        .map(|b| b.source_order)
        .or(entry.tracking_baseline_source_order);
    let base_uploaded = baseline_chapter.and_then(|b| b.uploaded_at);
    let base_id = entry.tracking_baseline_chapter_id;

    let chap_num = chapter
        .chapter_number
        .filter(|n| n.is_finite() && *n >= 0.0);

    if let (Some(c_num), Some(b_num)) = (chap_num, base_num) {
        match c_num.total_cmp(&b_num) {
            Ordering::Greater => return true,
            Ordering::Less => return false,
            Ordering::Equal => {
                if let Some(b_order) = base_order
                    && chapter.source_order != b_order
                {
                    return chapter.source_order > b_order;
                }
                return chapter.discovered_at > initialized_at
                    && base_id.is_none_or(|bid| chapter.id > bid);
            }
        }
    }

    if let Some(b_order) = base_order {
        if chapter.source_order > b_order {
            return true;
        }
        if chapter.source_order < b_order {
            return false;
        }
        if let (Some(c_up), Some(b_up)) = (chapter.uploaded_at, base_uploaded)
            && c_up != b_up
        {
            return c_up > b_up;
        }
    }

    chapter.discovered_at > initialized_at && base_id.is_none_or(|bid| chapter.id > bid)
}

pub fn is_chapter_acquired(
    chapter_id: u64,
    history: &HashMap<u64, UserChapterDownload>,
) -> bool {
    history.get(&chapter_id).is_some_and(|record| {
        record
            .restored_to_releases_at
            .is_none_or(|restored_at| record.last_downloaded_at >= restored_at)
    })
}

pub fn effective_release_timestamp(chapter: &Chapter) -> Timestamp {
    match chapter.uploaded_at {
        Some(uploaded) if uploaded > chapter.discovered_at => uploaded,
        _ => chapter.discovered_at,
    }
}

pub struct ReleasesQuery;

impl ReleasesQuery {
    pub async fn pending_count(user_id: u64) -> laravel::Result<usize> {
        Ok(Self::user_overview(user_id).await?.pending_chapters_count)
    }

    pub async fn user_overview(user_id: u64) -> laravel::Result<UserReleasesOverview> {
        let entries = LibraryEntry::query()
            .filter(LibraryEntry::user_id.eq(user_id))
            .with(LibraryEntry::manga.with(Manga::source))
            .get()
            .await?;

        if entries.is_empty() {
            return Ok(UserReleasesOverview {
                total_library_count: 0,
                tracked_count: 0,
                disabled_count: 0,
                unconfigured_count: 0,
                failed_count: 0,
                updated_manga_count: 0,
                pending_chapters_count: 0,
                last_checked_at: None,
                groups: Vec::new(),
                all_mangas: Vec::new(),
                all_pending_flat: Vec::new(),
            });
        }

        let manga_ids: Vec<u64> = entries.iter().map(|entry| entry.manga_id).collect();

        let update_states = MangaUpdateState::query()
            .filter(MangaUpdateState::manga_id.is_in(&manga_ids))
            .get()
            .await?;
        let state_by_manga: HashMap<u64, MangaUpdateState> = update_states
            .into_iter()
            .map(|state| (state.manga_id, state))
            .collect();

        let chapters = Chapter::query()
            .filter(Chapter::manga_id.is_in(&manga_ids) & Chapter::is_available.eq(true))
            .get()
            .await?;

        let chapter_ids: Vec<u64> = chapters.iter().map(|chapter| chapter.id).collect();

        let history_by_chapter: HashMap<u64, UserChapterDownload> = if chapter_ids.is_empty() {
            HashMap::new()
        } else {
            UserChapterDownload::query()
                .filter(
                    UserChapterDownload::user_id.eq(user_id)
                        & UserChapterDownload::chapter_id.is_in(&chapter_ids),
                )
                .get()
                .await?
                .into_iter()
                .map(|record| (record.chapter_id, record))
                .collect()
        };

        let downloads_by_chapter: HashMap<u64, ChapterDownload> = if chapter_ids.is_empty() {
            HashMap::new()
        } else {
            ChapterDownload::query()
                .filter(ChapterDownload::chapter_id.is_in(&chapter_ids))
                .get()
                .await?
                .into_iter()
                .map(|download| (download.chapter_id, download))
                .collect()
        };

        let mut chapters_by_manga: HashMap<u64, Vec<Chapter>> = HashMap::new();
        for chapter in chapters {
            chapters_by_manga
                .entry(chapter.manga_id)
                .or_default()
                .push(chapter);
        }

        let total_library_count = entries.len();
        let mut tracked_count = 0usize;
        let mut disabled_count = 0usize;
        let mut unconfigured_count = 0usize;
        let mut failed_count = 0usize;
        let mut last_checked_at: Option<Timestamp> = None;

        let mut groups: Vec<ReleaseMangaGroup> = Vec::new();
        let mut all_mangas: Vec<TrackingMangaOverview> = Vec::with_capacity(entries.len());

        for entry in entries {
            let manga: Manga = (*entry.manga).clone();
            let source: Source = (*entry.manga.source).clone();
            let update_state = state_by_manga.get(&manga.id).cloned();

            if let Some(checked) = update_state.as_ref().and_then(|s| s.last_checked_at) {
                last_checked_at = Some(match last_checked_at {
                    Some(prev) if prev >= checked => prev,
                    _ => checked,
                });
            }

            if entry.tracking_enabled {
                tracked_count += 1;
                if entry.tracking_initialized_at.is_none() {
                    unconfigured_count += 1;
                }
                if update_state
                    .as_ref()
                    .is_some_and(|state| state.consecutive_failures > 0)
                {
                    failed_count += 1;
                }
            } else {
                disabled_count += 1;
            }

            let mut manga_chapters = chapters_by_manga.remove(&manga.id).unwrap_or_default();
            manga_chapters.sort_by(compare_chapters_reading_order);

            let baseline_chapter = entry
                .tracking_baseline_chapter_id
                .and_then(|bid| manga_chapters.iter().find(|ch| ch.id == bid).cloned());

            let latest_available_chapter = manga_chapters.last().cloned();

            let mut last_acquired_pair: Option<(Chapter, Timestamp)> = None;
            for ch in &manga_chapters {
                if let Some(record) = history_by_chapter.get(&ch.id) {
                    let replace = match &last_acquired_pair {
                        None => true,
                        Some((prev_ch, prev_ts)) => {
                            record.last_downloaded_at > *prev_ts
                                || (record.last_downloaded_at == *prev_ts
                                    && compare_chapters_reading_order(ch, prev_ch)
                                        == Ordering::Greater)
                        }
                    };
                    if replace {
                        last_acquired_pair = Some((ch.clone(), record.last_downloaded_at));
                    }
                }
            }
            let (last_acquired_chapter, last_acquired_at) = match last_acquired_pair {
                Some((ch, ts)) => (Some(ch), Some(ts)),
                None => (None, None),
            };
            let suggested_baseline_chapter = last_acquired_chapter.clone();

            let mut pending_chapters = Vec::new();
            for ch in &manga_chapters {
                if is_chapter_after_baseline(ch, &entry, baseline_chapter.as_ref())
                    && !is_chapter_acquired(ch.id, &history_by_chapter)
                {
                    let dl = downloads_by_chapter.get(&ch.id);
                    let cbz_ready = dl.is_some_and(|item| {
                        item.status == DownloadStatus::Completed
                            && item
                                .storage_path
                                .as_deref()
                                .is_some_and(DownloadManager::is_safe_cbz_relative_path)
                    });
                    let release_timestamp = effective_release_timestamp(ch);
                    pending_chapters.push(PendingReleaseChapter {
                        chapter: ch.clone(),
                        cbz_ready,
                        download_status: dl.map(|item| item.status),
                        file_size_bytes: cbz_ready.then(|| dl.and_then(|item| item.file_size_bytes)).flatten(),
                        release_timestamp,
                    });
                }
            }

            let latest_release_at = pending_chapters
                .iter()
                .map(|item| item.release_timestamp)
                .max();
            let pending_count = pending_chapters.len();

            all_mangas.push(TrackingMangaOverview {
                entry: entry.clone(),
                manga: manga.clone(),
                source: source.clone(),
                update_state: update_state.clone(),
                baseline_chapter: baseline_chapter.clone(),
                last_acquired_chapter: last_acquired_chapter.clone(),
                last_acquired_at,
                latest_available_chapter: latest_available_chapter.clone(),
                suggested_baseline_chapter: suggested_baseline_chapter.clone(),
                available_chapters: manga_chapters,
                pending_count,
                latest_release_at,
            });

            if !pending_chapters.is_empty() {
                groups.push(ReleaseMangaGroup {
                    entry,
                    manga,
                    source,
                    update_state,
                    baseline_chapter,
                    last_acquired_chapter,
                    last_acquired_at,
                    latest_available_chapter,
                    suggested_baseline_chapter,
                    pending_chapters,
                    latest_release_at,
                });
            }
        }

        groups.sort_by(|a, b| {
            b.latest_release_at
                .cmp(&a.latest_release_at)
                .then_with(|| a.manga.title.to_lowercase().cmp(&b.manga.title.to_lowercase()))
                .then_with(|| a.manga.id.cmp(&b.manga.id))
        });

        all_mangas.sort_by(|a, b| {
            b.latest_release_at
                .cmp(&a.latest_release_at)
                .then_with(|| a.manga.title.to_lowercase().cmp(&b.manga.title.to_lowercase()))
                .then_with(|| a.manga.id.cmp(&b.manga.id))
        });

        let mut flat: Vec<(usize, usize)> = Vec::new();
        for (g_idx, group) in groups.iter().enumerate() {
            for c_idx in 0..group.pending_chapters.len() {
                flat.push((g_idx, c_idx));
            }
        }

        flat.sort_by(|&(ga, ca), &(gb, cb)| {
            let item_a = &groups[ga].pending_chapters[ca];
            let item_b = &groups[gb].pending_chapters[cb];
            item_b
                .release_timestamp
                .cmp(&item_a.release_timestamp)
                .then_with(|| {
                    compare_chapters_reading_order(&item_b.chapter, &item_a.chapter)
                })
                .then_with(|| groups[ga].manga.id.cmp(&groups[gb].manga.id))
        });

        let updated_manga_count = groups.len();
        let pending_chapters_count = flat.len();

        // Keep unused import check clean when HashSet isn't needed elsewhere.
        let _: Option<HashSet<u64>> = None;

        Ok(UserReleasesOverview {
            total_library_count,
            tracked_count,
            disabled_count,
            unconfigured_count,
            failed_count,
            updated_manga_count,
            pending_chapters_count,
            last_checked_at,
            groups,
            all_mangas,
            all_pending_flat: flat,
        })
    }

    pub async fn manga_tracking_overview(
        user_id: u64,
        manga_id: u64,
    ) -> laravel::Result<Option<TrackingMangaOverview>> {
        let Some(entry) = LibraryEntry::query()
            .filter(LibraryEntry::user_id.eq(user_id) & LibraryEntry::manga_id.eq(manga_id))
            .with(LibraryEntry::manga.with(Manga::source))
            .first()
            .await?
        else {
            return Ok(None);
        };

        let manga: Manga = (*entry.manga).clone();
        let source: Source = (*entry.manga.source).clone();
        let update_state = MangaUpdateState::first_where(MangaUpdateState::manga_id.eq(manga.id)).await?;

        let mut manga_chapters = Chapter::query()
            .filter(Chapter::manga_id.eq(manga.id) & Chapter::is_available.eq(true))
            .get()
            .await?;
        manga_chapters.sort_by(compare_chapters_reading_order);

        let chapter_ids: Vec<u64> = manga_chapters.iter().map(|ch| ch.id).collect();
        let history_by_chapter: HashMap<u64, UserChapterDownload> = if chapter_ids.is_empty() {
            HashMap::new()
        } else {
            UserChapterDownload::query()
                .filter(
                    UserChapterDownload::user_id.eq(user_id)
                        & UserChapterDownload::chapter_id.is_in(&chapter_ids),
                )
                .get()
                .await?
                .into_iter()
                .map(|record| (record.chapter_id, record))
                .collect()
        };

        let baseline_chapter = entry
            .tracking_baseline_chapter_id
            .and_then(|bid| manga_chapters.iter().find(|ch| ch.id == bid).cloned());
        let latest_available_chapter = manga_chapters.last().cloned();

        let mut last_acquired_pair: Option<(Chapter, Timestamp)> = None;
        for ch in &manga_chapters {
            if let Some(record) = history_by_chapter.get(&ch.id) {
                let replace = match &last_acquired_pair {
                    None => true,
                    Some((prev_ch, prev_ts)) => {
                        record.last_downloaded_at > *prev_ts
                            || (record.last_downloaded_at == *prev_ts
                                && compare_chapters_reading_order(ch, prev_ch) == Ordering::Greater)
                    }
                };
                if replace {
                    last_acquired_pair = Some((ch.clone(), record.last_downloaded_at));
                }
            }
        }
        let (last_acquired_chapter, last_acquired_at) = match last_acquired_pair {
            Some((ch, ts)) => (Some(ch), Some(ts)),
            None => (None, None),
        };
        let suggested_baseline_chapter = last_acquired_chapter.clone();

        let mut pending_count = 0usize;
        let mut latest_release_at: Option<Timestamp> = None;
        for ch in &manga_chapters {
            if is_chapter_after_baseline(ch, &entry, baseline_chapter.as_ref())
                && !is_chapter_acquired(ch.id, &history_by_chapter)
            {
                pending_count += 1;
                let ts = effective_release_timestamp(ch);
                latest_release_at = Some(match latest_release_at {
                    Some(prev) if prev >= ts => prev,
                    _ => ts,
                });
            }
        }

        Ok(Some(TrackingMangaOverview {
            entry,
            manga,
            source,
            update_state,
            baseline_chapter,
            last_acquired_chapter,
            last_acquired_at,
            latest_available_chapter,
            suggested_baseline_chapter,
            available_chapters: manga_chapters,
            pending_count,
            latest_release_at,
        }))
    }
}
