use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{
    Chapter, DownloadStatus, LibraryEntry, Manga, Source, TrackingStatus, User,
};
use crate::services::catalog::{
    CatalogError, CatalogProvider, RemoteChapter, RemoteMangaDetails, RemoteMangaRef,
    RemoteMangaStatus,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MangaDetailView {
    remote_id: String,
    external_id: String,
    title: String,
    source_external_id: String,
    source_name: String,
    author: Option<String>,
    artist: Option<String>,
    description: Option<String>,
    genres: Vec<String>,
    status: RemoteMangaStatus,
    source_url: Option<String>,
    cover_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryStateView {
    entry_id: u64,
    tracking_status: TrackingStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChapterDownloadStateView {
    download_id: u64,
    status: DownloadStatus,
    downloaded_pages: i32,
    total_pages: i32,
    file_size_bytes: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChaptersPayload {
    items: Vec<RemoteChapter>,
    error: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(remote_id): Params<String>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Page> {
    let provider_id = provider.provider_id().to_owned();
    let reference = RemoteMangaRef::new(&provider_id, &remote_id);

    let details = match provider.get_manga(&reference).await {
        Ok(details) => details,
        Err(CatalogError::NotFound { .. }) => laravel::abort!(404, "Mangá não encontrado."),
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);

            return Ok(inertia::render(
                "Mangas/Show",
                props! {
                    manga => Option::<MangaDetailView>::None,
                    libraryEntry => Option::<LibraryStateView>::None,
                    tracking => Option::<MangaTrackingView>::None,
                    chapterDownloads => HashMap::<String, ChapterDownloadStateView>::new(),
                    providerError => Some(message),
                    chapters => ChaptersPayload { items: Vec::new(), error: None },
                },
            ));
        }
    };

    let (library_entry, tracking, chapter_downloads) = find_local_manga_state(&user, &details).await?;
    let local_manga_id = tracking.as_ref().map(|item| item.manga_id);
    let manga_view = build_manga_view(&details);
    let chapter_ref = reference.clone();

    Ok(inertia::render(
        "Mangas/Show",
        props! {
            manga => Some(manga_view),
            libraryEntry => library_entry,
            tracking => tracking,
            chapterDownloads => chapter_downloads,
            providerError => Option::<String>::None,
            chapters => inertia::defer(async move || {
                let provider = laravel::resolve::<dyn CatalogProvider>().await?;

                let payload = match provider.list_chapters(&chapter_ref).await {
                    Ok(items) => {
                        if let Some(manga_id) = local_manga_id {
                            if let Ok(Some(manga)) = crate::models::Manga::find(manga_id).await {
                                let _ = crate::services::releases::discovery::sync_chapters_preserving_discovery(&manga, &items).await;
                            }
                        }
                        ChaptersPayload { items, error: None }
                    }
                    Err(error) => {
                        let message = error.to_string();
                        laravel::report(error);
                        ChaptersPayload {
                            items: Vec::new(),
                            error: Some(message),
                        }
                    }
                };

                Ok::<_, laravel::Error>(payload)
            })
            .group("chapters"),
        },
    ))
}

fn build_manga_view(details: &RemoteMangaDetails) -> MangaDetailView {
    MangaDetailView {
        remote_id: details.remote_id.clone(),
        external_id: details.external_id.clone(),
        title: details.title.clone(),
        source_external_id: details.source_external_id.clone(),
        source_name: details
            .source_name
            .clone()
            .unwrap_or_else(|| details.source_external_id.clone()),
        author: details.author.clone(),
        artist: details.artist.clone(),
        description: details.description.clone(),
        genres: details.genres.clone(),
        status: details.status,
        source_url: details.source_url.clone(),
        cover_url: details
            .cover_key
            .as_deref()
            .map(|key| format!("/covers/{key}")),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MangaTrackingChapterOptionView {
    id: u64,
    name: String,
    chapter_number: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MangaTrackingView {
    entry_id: u64,
    manga_id: u64,
    tracking_enabled: bool,
    tracking_initialized: bool,
    baseline_chapter_id: Option<u64>,
    baseline_chapter_name: Option<String>,
    last_acquired_chapter_name: Option<String>,
    last_acquired_at: Option<String>,
    latest_available_chapter_name: Option<String>,
    pending_count: usize,
    last_checked_at: Option<String>,
    last_successful_check_at: Option<String>,
    last_error: Option<String>,
    suggested_baseline_chapter_id: Option<u64>,
    suggested_baseline_chapter_name: Option<String>,
    local_chapters: Vec<MangaTrackingChapterOptionView>,
}

async fn find_local_manga_state(
    user: &User,
    details: &RemoteMangaDetails,
) -> laravel::Result<(
    Option<LibraryStateView>,
    Option<MangaTrackingView>,
    HashMap<String, ChapterDownloadStateView>,
)> {
    let Some(source) = Source::first_where(
        Source::provider.eq(&details.provider) & Source::external_id.eq(&details.source_external_id),
    )
    .await?
    else {
        return Ok((None, None, HashMap::new()));
    };

    let Some(manga) = Manga::first_where(
        Manga::source_id.eq(source.id) & Manga::external_id.eq(&details.external_id),
    )
    .await?
    else {
        return Ok((None, None, HashMap::new()));
    };

    let entry = LibraryEntry::first_where(
        LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga.id),
    )
    .await?;

    let chapters = Chapter::query()
        .filter(Chapter::manga_id.eq(manga.id))
        .with(Chapter::download)
        .get()
        .await?;

    let mut download_map = HashMap::new();
    for chapter in chapters {
        if let Some(download) = chapter.download.as_ref() {
            download_map.insert(
                chapter.external_id,
                ChapterDownloadStateView {
                    download_id: download.id,
                    status: download.status,
                    downloaded_pages: download.downloaded_pages,
                    total_pages: download.total_pages,
                    file_size_bytes: download.file_size_bytes,
                },
            );
        }
    }

    let tracking_view = if let Some(ref entry) = entry {
        crate::services::releases::ReleasesQuery::manga_tracking_overview(user.id, entry.manga_id)
            .await?
            .map(|overview| MangaTrackingView {
                entry_id: overview.entry.id,
                manga_id: overview.manga.id,
                tracking_enabled: overview.entry.tracking_enabled,
                tracking_initialized: overview.entry.tracking_initialized_at.is_some(),
                baseline_chapter_id: overview.entry.tracking_baseline_chapter_id,
                baseline_chapter_name: overview.baseline_chapter.map(|ch| ch.name),
                last_acquired_chapter_name: overview.last_acquired_chapter.map(|ch| ch.name),
                last_acquired_at: overview.last_acquired_at.map(|ts| ts.to_string()),
                latest_available_chapter_name: overview.latest_available_chapter.map(|ch| ch.name),
                pending_count: overview.pending_count,
                last_checked_at: overview
                    .update_state
                    .as_ref()
                    .and_then(|s| s.last_checked_at.as_ref().map(ToString::to_string)),
                last_successful_check_at: overview
                    .update_state
                    .as_ref()
                    .and_then(|s| s.last_successful_check_at.as_ref().map(ToString::to_string)),
                last_error: overview.update_state.and_then(|s| s.last_error),
                suggested_baseline_chapter_id: overview
                    .suggested_baseline_chapter
                    .as_ref()
                    .map(|ch| ch.id),
                suggested_baseline_chapter_name: overview
                    .suggested_baseline_chapter
                    .map(|ch| ch.name),
                local_chapters: overview
                    .available_chapters
                    .into_iter()
                    .rev()
                    .take(300)
                    .map(|ch| MangaTrackingChapterOptionView {
                        id: ch.id,
                        name: ch.name,
                        chapter_number: ch.chapter_number,
                    })
                    .collect(),
            })
    } else {
        None
    };

    let library_state = entry.map(|entry| LibraryStateView {
        entry_id: entry.id,
        tracking_status: entry.tracking_status,
    });

    Ok((library_state, tracking_view, download_map))
}
