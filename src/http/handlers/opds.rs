use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use laravel::http::{File, Method, StatusCode, header};
use laravel::prelude::*;
use laravel::task;

use crate::config::downloads::DownloadConfig;
use crate::http::handlers::covers::stream_image_response;
use crate::models::{
    Chapter, ChapterDownload, ChapterDownloadPolicy, DownloadStatus, LibraryEntry, Manga,
    MangaStatus, Source, TrackingStatus, User,
};
use crate::services::catalog::{CatalogError, CatalogProvider, RemoteMangaRef};
use crate::services::downloads::{DownloadManager, EnsureDownloadOutcome};
use crate::services::opds::{
    CBZ_MIME, OPENSEARCH_MIME, OpdsAcquisitionEntry, OpdsFeedKind, OpdsFeedMeta,
    OpdsNavigationEntry, OpdsPagination, render_acquisition_feed, render_navigation_feed,
    render_opensearch_description,
};
use crate::services::releases::{PendingReleaseChapter, ReleasesQuery, stream_cbz_with_tracking};

const ON_DEMAND_POLL_INTERVAL_MS: i64 = 400;

#[laravel::query]
pub struct OpdsPageQuery {
    pub page: Option<usize>,
}

#[laravel::query]
pub struct OpdsSearchQuery {
    pub q: Option<String>,
    pub page: Option<usize>,
}

pub async fn root(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let now = current_rfc3339();
    let pending_count = ReleasesQuery::pending_count(user.id).await?;
    let releases_title = if pending_count > 0 {
        format!("Novos capítulos ({pending_count})")
    } else {
        "Novos capítulos".to_owned()
    };
    let releases_content = if pending_count == 1 {
        "1 lançamento pendente nos mangás acompanhados.".to_owned()
    } else if pending_count > 1 {
        format!("{pending_count} lançamentos pendentes nos mangás acompanhados.")
    } else {
        "Nenhum lançamento pendente no momento.".to_owned()
    };

    let entries = vec![
        OpdsNavigationEntry {
            id: "urn:mangahub:opds:library".to_owned(),
            title: "Minha Biblioteca".to_owned(),
            updated: now.clone(),
            content: "Todos os mangás da sua biblioteca com capítulos disponíveis sob demanda."
                .to_owned(),
            author: None,
            categories: Vec::new(),
            href: "/opds/library".to_owned(),
            target_kind: OpdsFeedKind::Navigation,
            cover_href: None,
        },
        OpdsNavigationEntry {
            id: "urn:mangahub:opds:releases".to_owned(),
            title: releases_title,
            updated: now.clone(),
            content: releases_content,
            author: None,
            categories: Vec::new(),
            href: "/opds/releases".to_owned(),
            target_kind: OpdsFeedKind::Navigation,
            cover_href: None,
        },
        OpdsNavigationEntry {
            id: "urn:mangahub:opds:recent".to_owned(),
            title: "Capítulos Prontos (CBZ)".to_owned(),
            updated: now.clone(),
            content: "Últimos capítulos CBZ já gerados e prontos para download imediato."
                .to_owned(),
            author: None,
            categories: Vec::new(),
            href: "/opds/recent".to_owned(),
            target_kind: OpdsFeedKind::Acquisition,
            cover_href: None,
        },
    ];

    let meta = OpdsFeedMeta {
        id: "urn:mangahub:opds:root",
        title: "MangaHub",
        updated: &now,
        self_href: "/opds",
        up_href: None,
        include_search: true,
        pagination: None,
    };

    let xml = render_navigation_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Navigation))
}

pub async fn releases(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OpdsPageQuery>,
) -> laravel::Result<Response> {
    let overview = ReleasesQuery::user_overview(user.id).await?;
    let per_page = opds_page_size();
    let total_items = overview.groups.len();
    let pagination = OpdsPagination {
        page: query.page.unwrap_or(1).max(1),
        per_page,
        total_items,
        base_path: "/opds/releases".to_owned(),
        extra_query: None,
    };
    let current_page = pagination.clamped_page();
    let start = (current_page - 1) * per_page;

    let mut entries: Vec<OpdsNavigationEntry> = Vec::new();
    let now = current_rfc3339();
    let feed_updated = overview
        .groups
        .first()
        .and_then(|g| g.latest_release_at)
        .map(|ts| ts.to_string())
        .unwrap_or_else(|| now.clone());

    if current_page == 1 && overview.pending_chapters_count > 0 {
        entries.push(OpdsNavigationEntry {
            id: "urn:mangahub:opds:releases:all".to_owned(),
            title: format!("Todos os lançamentos ({})", overview.pending_chapters_count),
            updated: feed_updated.clone(),
            content: "Lista corrida de todos os capítulos pendentes, do mais recente ao mais antigo."
                .to_owned(),
            author: None,
            categories: Vec::new(),
            href: "/opds/releases/all".to_owned(),
            target_kind: OpdsFeedKind::Acquisition,
            cover_href: None,
        });
    }

    for group in overview.groups.into_iter().skip(start).take(per_page) {
        let count = group.pending_chapters.len();
        let newest_name = group
            .pending_chapters
            .last()
            .map(|item| item.chapter.name.as_str())
            .unwrap_or("Novo capítulo");
        let content = if count == 1 {
            format!("1 novo capítulo · Mais recente: {newest_name}")
        } else {
            format!("{count} novos capítulos · Mais recente: {newest_name}")
        };

        let mut categories = group.manga.genres.0.clone();
        if categories.len() > 5 {
            categories.truncate(5);
        }

        entries.push(OpdsNavigationEntry {
            id: format!("urn:mangahub:opds:releases:manga:{}", group.manga.id),
            title: format!("{} ({count} {})", group.manga.title, if count == 1 { "novo" } else { "novos" }),
            updated: group
                .latest_release_at
                .map(|ts| ts.to_string())
                .unwrap_or_else(|| now.clone()),
            content,
            author: group.manga.author.clone(),
            categories,
            href: format!("/opds/releases/mangas/{}", group.manga.id),
            target_kind: OpdsFeedKind::Acquisition,
            cover_href: group
                .manga
                .remote_id
                .as_ref()
                .map(|_| format!("/opds/covers/{}", group.manga.id)),
        });
    }

    let self_href = pagination.page_href(current_page);
    let title = if overview.pending_chapters_count > 0 {
        format!("MangaHub — Novos capítulos ({})", overview.pending_chapters_count)
    } else {
        "MangaHub — Novos capítulos".to_owned()
    };
    let meta = OpdsFeedMeta {
        id: "urn:mangahub:opds:releases",
        title: &title,
        updated: &feed_updated,
        self_href: &self_href,
        up_href: Some("/opds"),
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_navigation_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Navigation))
}

pub async fn releases_all(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OpdsPageQuery>,
) -> laravel::Result<Response> {
    let overview = ReleasesQuery::user_overview(user.id).await?;
    let per_page = opds_page_size();
    let total_items = overview.all_pending_flat.len();
    let pagination = OpdsPagination {
        page: query.page.unwrap_or(1).max(1),
        per_page,
        total_items,
        base_path: "/opds/releases/all".to_owned(),
        extra_query: None,
    };
    let current_page = pagination.clamped_page();
    let start = (current_page - 1) * per_page;

    let slice = overview
        .all_pending_flat
        .iter()
        .skip(start)
        .take(per_page);

    let mut entries = Vec::new();
    let mut feed_updated: Option<String> = None;

    for &(g_idx, c_idx) in slice {
        let group = &overview.groups[g_idx];
        let pending = &group.pending_chapters[c_idx];
        if feed_updated.is_none() {
            feed_updated = Some(pending.release_timestamp.to_string());
        }
        entries.push(build_pending_release_acquisition_entry(
            &group.manga,
            Some(group.source.lang.as_str()),
            pending,
            true,
        ));
    }

    let feed_updated = feed_updated.unwrap_or_else(current_rfc3339);
    let self_href = pagination.page_href(current_page);
    let meta = OpdsFeedMeta {
        id: "urn:mangahub:opds:releases:all",
        title: "MangaHub — Todos os lançamentos",
        updated: &feed_updated,
        self_href: &self_href,
        up_href: Some("/opds/releases"),
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_acquisition_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Acquisition))
}

pub async fn releases_manga(
    Authenticated(user): Authenticated<User>,
    manga: Manga,
    Query(query): Query<OpdsPageQuery>,
) -> laravel::Result<Response> {
    let in_library = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga.id))
        .exists()
        .await?;

    if !in_library {
        laravel::abort!(404);
    }

    let overview = ReleasesQuery::user_overview(user.id).await?;
    let group = overview
        .groups
        .into_iter()
        .find(|item| item.manga.id == manga.id);

    let (source_lang, pending_chapters) = match group {
        Some(item) => (Some(item.source.lang), item.pending_chapters),
        None => (None, Vec::new()),
    };

    let per_page = opds_page_size();
    let total_items = pending_chapters.len();
    let base_path = format!("/opds/releases/mangas/{}", manga.id);
    let pagination = OpdsPagination {
        page: query.page.unwrap_or(1).max(1),
        per_page,
        total_items,
        base_path,
        extra_query: None,
    };
    let current_page = pagination.clamped_page();
    let start = (current_page - 1) * per_page;

    let page_items: Vec<PendingReleaseChapter> = pending_chapters
        .into_iter()
        .skip(start)
        .take(per_page)
        .collect();

    let feed_updated = page_items
        .iter()
        .map(|item| item.release_timestamp.to_string())
        .max()
        .unwrap_or_else(current_rfc3339);

    let entries: Vec<OpdsAcquisitionEntry> = page_items
        .iter()
        .map(|pending| {
            build_pending_release_acquisition_entry(
                &manga,
                source_lang.as_deref(),
                pending,
                false,
            )
        })
        .collect();

    let feed_id = format!("urn:mangahub:opds:releases:manga:{}", manga.id);
    let title = format!("{} — Novos capítulos", manga.title);
    let self_href = pagination.page_href(current_page);
    let meta = OpdsFeedMeta {
        id: &feed_id,
        title: &title,
        updated: &feed_updated,
        self_href: &self_href,
        up_href: Some("/opds/releases"),
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_acquisition_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Acquisition))
}

pub async fn opensearch(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    let xml = render_opensearch_description()?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, OPENSEARCH_MIME),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        xml,
    )
        .into_response())
}

pub async fn library(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OpdsPageQuery>,
) -> laravel::Result<Response> {
    let library_entries = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .with(LibraryEntry::manga.with(Manga::source))
        .get()
        .await?;

    render_library_feed(
        library_entries,
        query.page.unwrap_or(1),
        "urn:mangahub:opds:library",
        "MangaHub — Minha Biblioteca",
        "/opds/library",
        None,
        Some("/opds"),
    )
    .await
}

pub async fn search(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OpdsSearchQuery>,
) -> laravel::Result<Response> {
    let raw_term = query.q.as_deref().unwrap_or("").trim();
    let needle = raw_term.to_lowercase();

    let library_entries = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .with(LibraryEntry::manga.with(Manga::source))
        .get()
        .await?;

    let filtered: Vec<LibraryEntry> = if needle.is_empty() {
        library_entries
    } else {
        library_entries
            .into_iter()
            .filter(|entry| manga_matches_search(&entry.manga, &needle))
            .collect()
    };

    let title = if raw_term.is_empty() {
        "MangaHub — Busca na Biblioteca".to_owned()
    } else {
        format!("MangaHub — Busca: {raw_term}")
    };
    let extra_query = (!raw_term.is_empty()).then(|| format!("q={}", encode_query_value(raw_term)));

    render_library_feed(
        filtered,
        query.page.unwrap_or(1),
        "urn:mangahub:opds:search",
        &title,
        "/opds/search",
        extra_query,
        Some("/opds/library"),
    )
    .await
}

pub async fn recent(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OpdsPageQuery>,
) -> laravel::Result<Response> {
    let mut visible = load_user_completed_downloads(&user).await?;
    visible.sort_by(|a, b| {
        let a_ts = a.completed_at.unwrap_or(a.updated_at);
        let b_ts = b.completed_at.unwrap_or(b.updated_at);
        b_ts.cmp(&a_ts).then_with(|| b.id.cmp(&a.id))
    });

    let per_page = opds_page_size();
    let total_items = visible.len();
    let pagination = OpdsPagination {
        page: query.page.unwrap_or(1).max(1),
        per_page,
        total_items,
        base_path: "/opds/recent".to_owned(),
        extra_query: None,
    };
    let current_page = pagination.clamped_page();
    let start = (current_page - 1) * per_page;

    let page_items: Vec<ChapterDownload> = visible.into_iter().skip(start).take(per_page).collect();

    let feed_updated = page_items
        .first()
        .map(|item| item.completed_at.unwrap_or(item.updated_at).to_string())
        .unwrap_or_else(current_rfc3339);

    let entries: Vec<OpdsAcquisitionEntry> = page_items
        .into_iter()
        .map(|download| build_ready_acquisition_entry(&download))
        .collect();

    let self_href = pagination.page_href(current_page);
    let meta = OpdsFeedMeta {
        id: "urn:mangahub:opds:recent",
        title: "MangaHub — Capítulos Prontos (CBZ)",
        updated: &feed_updated,
        self_href: &self_href,
        up_href: Some("/opds"),
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_acquisition_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Acquisition))
}

pub async fn manga(
    Authenticated(user): Authenticated<User>,
    manga: Manga,
    Query(query): Query<OpdsPageQuery>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Response> {
    if !user_can_access_manga(&user, manga.id).await? {
        laravel::abort!(404);
    }

    // Sync chapter metadata from Suwayomi using composite-keyed cache TTL;
    // never triggers CBZ generation and falls back gracefully if Suwayomi is offline.
    DownloadManager::sync_manga_chapters_cached(&manga, &*provider, false).await?;

    let per_page = opds_page_size();
    let total_items = Chapter::query()
        .filter(Chapter::manga_id.eq(manga.id))
        .count()
        .await? as usize;

    let base_path = format!("/opds/mangas/{}", manga.id);
    let pagination = OpdsPagination {
        page: query.page.unwrap_or(1).max(1),
        per_page,
        total_items,
        base_path,
        extra_query: None,
    };
    let current_page = pagination.clamped_page();

    let chapters = if total_items == 0 {
        Vec::new()
    } else {
        Chapter::query()
            .filter(Chapter::manga_id.eq(manga.id))
            .order_by(Chapter::source_order.desc())
            .order_by(Chapter::chapter_number.desc())
            .order_by(Chapter::id.desc())
            .for_page(current_page as u64, per_page as u64)
            .with(Chapter::download)
            .get()
            .await?
    };

    let source_lang = Source::find(manga.source_id)
        .await?
        .map(|source| source.lang);

    let feed_updated = chapters
        .iter()
        .map(|chapter| chapter_updated_timestamp(chapter))
        .max()
        .unwrap_or_else(current_rfc3339);

    let entries: Vec<OpdsAcquisitionEntry> = chapters
        .iter()
        .map(|chapter| build_chapter_acquisition_entry(&manga, source_lang.as_deref(), chapter))
        .collect();

    let feed_id = stable_manga_urn(&manga);
    let self_href = pagination.page_href(current_page);
    let meta = OpdsFeedMeta {
        id: &feed_id,
        title: &manga.title,
        updated: &feed_updated,
        self_href: &self_href,
        up_href: Some("/opds/library"),
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_acquisition_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Acquisition))
}

pub async fn acquire_chapter(
    Authenticated(user): Authenticated<User>,
    manga: Manga,
    Params(params): Params<AcquireChapterParams>,
    request: Request,
) -> laravel::Result<Response> {
    let chapter_id: u64 = params
        .filename
        .strip_suffix(".cbz")
        .and_then(|id| id.parse().ok())
        .or_abort(404)?;

    let in_library = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga.id))
        .exists()
        .await?;

    if !in_library {
        laravel::abort!(404);
    }

    let chapter = Chapter::find(chapter_id).await?.or_abort(404)?;
    if chapter.manga_id != manga.id {
        laravel::abort!(404);
    }

    let range_header = request.header("range").map(str::to_owned);

    // HEAD probes inspect headers without triggering on-demand CBZ generation or acquisition history.
    if request.method() == Method::HEAD {
        if let Some(existing) =
            ChapterDownload::first_where(ChapterDownload::chapter_id.eq(chapter.id)).await?
            && let Some(full_path) = DownloadManager::validate_stored_cbz(&existing).await
        {
            let download_name = build_cbz_download_filename(&manga.title, &chapter.name, chapter.id);
            return Ok(File::download(full_path)
                .name(download_name)
                .content_type(CBZ_MIME)
                .into_response());
        }

        return Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, CBZ_MIME),
                (header::CACHE_CONTROL, "private, no-store"),
            ],
        )
            .into_response());
    }

    let outcome = DownloadManager::ensure_chapter_download(&user, &manga, &chapter).await?;

    let download = match outcome {
        EnsureDownloadOutcome::Ready(download) => {
            if let Some(file_resp) = serve_verified_cbz_tracked(
                &download,
                &manga,
                &chapter,
                user.id,
                range_header.clone(),
            )
            .await?
            {
                return Ok(file_resp);
            }
            return Ok(retry_later_response(
                "Capítulo em regeneração no servidor. Tente baixar novamente em alguns segundos.",
                true,
            ));
        }
        EnsureDownloadOutcome::InProgress(download) | EnsureDownloadOutcome::Enqueued(download) => {
            download
        }
    };

    // Fast-path check (e.g., sync queue in tests or already-finished job).
    if let Some(latest) = ChapterDownload::find(download.id).await? {
        if let Some(file_resp) = serve_verified_cbz_tracked(
            &latest,
            &manga,
            &chapter,
            user.id,
            range_header.clone(),
        )
        .await?
        {
            return Ok(file_resp);
        }
        if matches!(
            latest.status,
            DownloadStatus::Failed | DownloadStatus::Cancelled
        ) {
            return Ok(retry_later_response(
                "Falha ao gerar o arquivo CBZ deste capítulo. Tente novamente.",
                false,
            ));
        }
    }

    // Bounded wait strictly below KOReader's 15s FILE_BLOCK_TIMEOUT.
    let wait_seconds = laravel::config()
        .section::<DownloadConfig>()
        .effective_opds_wait_seconds();

    if wait_seconds > 0 {
        let deadline = Instant::now() + Duration::from_secs(wait_seconds);

        while Instant::now() < deadline {
            task::sleep(ON_DEMAND_POLL_INTERVAL_MS.milliseconds()).await;

            let Some(latest) = ChapterDownload::find(download.id).await? else {
                return Ok(retry_later_response(
                    "Download interrompido. Tente novamente.",
                    false,
                ));
            };

            match latest.status {
                DownloadStatus::Completed => {
                    if let Some(file_resp) = serve_verified_cbz_tracked(
                        &latest,
                        &manga,
                        &chapter,
                        user.id,
                        range_header.clone(),
                    )
                    .await?
                    {
                        return Ok(file_resp);
                    }
                    return Ok(retry_later_response(
                        "O arquivo CBZ gerado não pôde ser validado. Tente novamente.",
                        false,
                    ));
                }
                DownloadStatus::Failed | DownloadStatus::Cancelled => {
                    return Ok(retry_later_response(
                        "Falha ao gerar o arquivo CBZ deste capítulo. Tente novamente.",
                        false,
                    ));
                }
                DownloadStatus::Pending | DownloadStatus::Downloading => {}
            }
        }
    }

    Ok(retry_later_response(
        "Capítulo em geração no servidor. Tente baixar novamente em alguns segundos.",
        true,
    ))
}

#[derive(serde::Deserialize)]
pub struct AcquireChapterParams {
    pub filename: String,
}

pub async fn cover(
    Authenticated(user): Authenticated<User>,
    manga: Manga,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Response> {
    if !user_can_access_manga(&user, manga.id).await? {
        laravel::abort!(404);
    }

    let Some(remote_id) = manga.remote_id.as_deref() else {
        laravel::abort!(404);
    };

    let reference = RemoteMangaRef::new(provider.provider_id(), remote_id);
    let stream = match provider.fetch_cover(&reference).await {
        Ok(stream) => stream,
        Err(CatalogError::NotFound { .. }) => laravel::abort!(404),
        Err(error) => return Err(error.into()),
    };

    Ok(stream_image_response(stream, "private, max-age=86400"))
}

pub async fn chapter(
    Authenticated(user): Authenticated<User>,
    Params(filename): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let download_id: u64 = filename
        .strip_suffix(".cbz")
        .and_then(|id| id.parse().ok())
        .or_abort(404)?;

    let download = ChapterDownload::query()
        .with(ChapterDownload::chapter.with(Chapter::manga))
        .find(download_id)
        .await?
        .or_abort(404)?;

    user.authorize(ChapterDownloadPolicy::access, &download)
        .await?;

    let Some(full_path) = DownloadManager::validate_stored_cbz(&download).await else {
        laravel::abort!(404);
    };

    let download_name = build_cbz_download_filename(
        &download.chapter.manga.title,
        &download.chapter.name,
        download.chapter_id,
    );

    if request.method() == Method::HEAD {
        return Ok(File::download(full_path)
            .name(download_name)
            .content_type(CBZ_MIME)
            .into_response());
    }

    let range_header = request.header("range").map(str::to_owned);
    stream_cbz_with_tracking(
        full_path,
        download_name,
        range_header,
        user.id,
        download.chapter_id,
    )
    .await
}

async fn render_library_feed(
    mut library_entries: Vec<LibraryEntry>,
    requested_page: usize,
    feed_id: &str,
    feed_title: &str,
    base_path: &str,
    extra_query: Option<String>,
    up_href: Option<&str>,
) -> laravel::Result<Response> {
    library_entries.sort_by(|a, b| {
        a.manga
            .title
            .to_lowercase()
            .cmp(&b.manga.title.to_lowercase())
            .then_with(|| a.manga.id.cmp(&b.manga.id))
    });

    let per_page = opds_page_size();
    let total_items = library_entries.len();
    let pagination = OpdsPagination {
        page: requested_page.max(1),
        per_page,
        total_items,
        base_path: base_path.to_owned(),
        extra_query,
    };
    let current_page = pagination.clamped_page();
    let start = (current_page - 1) * per_page;

    let page_entries: Vec<LibraryEntry> = library_entries
        .into_iter()
        .skip(start)
        .take(per_page)
        .collect();

    let page_manga_ids: Vec<u64> = page_entries.iter().map(|entry| entry.manga.id).collect();
    let ready_counts = count_ready_cbz_by_manga(&page_manga_ids).await?;

    let feed_updated = page_entries
        .iter()
        .map(|entry| entry.last_updated_at.unwrap_or(entry.updated_at).to_string())
        .max()
        .unwrap_or_else(current_rfc3339);

    let entries: Vec<OpdsNavigationEntry> = page_entries
        .into_iter()
        .map(|entry| {
            let manga = &entry.manga;
            let ready_count = ready_counts.get(&manga.id).copied().unwrap_or(0);
            let mut summary_parts = vec![
                manga.source.name.clone(),
                tracking_status_label(entry.tracking_status).to_owned(),
                publication_status_label(manga.status).to_owned(),
            ];
            if ready_count == 1 {
                summary_parts.push("1 CBZ pronto".to_owned());
            } else if ready_count > 1 {
                summary_parts.push(format!("{ready_count} CBZs prontos"));
            } else {
                summary_parts.push("Capítulos sob demanda".to_owned());
            }

            let mut categories = manga.genres.0.clone();
            if categories.len() > 5 {
                categories.truncate(5);
            }

            OpdsNavigationEntry {
                id: stable_manga_urn(manga),
                title: manga.title.clone(),
                updated: entry.last_updated_at.unwrap_or(entry.updated_at).to_string(),
                content: summary_parts.join(" · "),
                author: manga.author.clone(),
                categories,
                href: format!("/opds/mangas/{}", manga.id),
                target_kind: OpdsFeedKind::Acquisition,
                cover_href: manga
                    .remote_id
                    .as_ref()
                    .map(|_| format!("/opds/covers/{}", manga.id)),
            }
        })
        .collect();

    let self_href = pagination.page_href(current_page);
    let meta = OpdsFeedMeta {
        id: feed_id,
        title: feed_title,
        updated: &feed_updated,
        self_href: &self_href,
        up_href,
        include_search: true,
        pagination: Some(&pagination),
    };

    let xml = render_navigation_feed(&meta, &entries)?;
    Ok(xml_response(xml, OpdsFeedKind::Navigation))
}

async fn count_ready_cbz_by_manga(manga_ids: &[u64]) -> laravel::Result<HashMap<u64, usize>> {
    if manga_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let chapters = Chapter::query()
        .filter(Chapter::manga_id.is_in(manga_ids))
        .with(Chapter::download)
        .get()
        .await?;

    let mut counts: HashMap<u64, usize> = HashMap::new();
    for chapter in chapters {
        if let Some(download) = chapter.download.as_ref()
            && download.status == DownloadStatus::Completed
            && download
                .storage_path
                .as_deref()
                .is_some_and(DownloadManager::is_safe_cbz_relative_path)
        {
            *counts.entry(chapter.manga_id).or_insert(0) += 1;
        }
    }

    Ok(counts)
}

async fn serve_verified_cbz_tracked(
    download: &ChapterDownload,
    manga: &Manga,
    chapter: &Chapter,
    user_id: u64,
    range_header: Option<String>,
) -> laravel::Result<Option<Response>> {
    let Some(full_path) = DownloadManager::validate_stored_cbz(download).await else {
        return Ok(None);
    };
    let download_name = build_cbz_download_filename(&manga.title, &chapter.name, chapter.id);

    let response = stream_cbz_with_tracking(
        full_path,
        download_name,
        range_header,
        user_id,
        chapter.id,
    )
    .await?;

    Ok(Some(response))
}

fn retry_later_response(message: &'static str, include_retry_after: bool) -> Response {
    let response = (
        StatusCode::SERVICE_UNAVAILABLE,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        message,
    )
        .into_response();

    if include_retry_after {
        response.with_header("retry-after", "10")
    } else {
        response
    }
}

async fn load_user_completed_downloads(user: &User) -> laravel::Result<Vec<ChapterDownload>> {
    let library_manga_ids: HashSet<u64> = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .pluck(LibraryEntry::manga_id)
        .await?
        .into_iter()
        .collect();

    let completed = ChapterDownload::query()
        .filter(ChapterDownload::status.eq(DownloadStatus::Completed))
        .with(ChapterDownload::chapter.with(Chapter::manga.with(Manga::source)))
        .get()
        .await?;

    Ok(completed
        .into_iter()
        .filter(|download| {
            download
                .storage_path
                .as_deref()
                .is_some_and(DownloadManager::is_safe_cbz_relative_path)
                && (download.requested_by_user_id == Some(user.id)
                    || library_manga_ids.contains(&download.chapter.manga_id))
        })
        .collect())
}

async fn user_can_access_manga(user: &User, manga_id: u64) -> laravel::Result<bool> {
    let in_library = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga_id))
        .exists()
        .await?;

    if in_library {
        return Ok(true);
    }

    let chapter_ids: Vec<u64> = Chapter::query()
        .filter(Chapter::manga_id.eq(manga_id))
        .pluck(Chapter::id)
        .await?;

    if chapter_ids.is_empty() {
        return Ok(false);
    }

    ChapterDownload::query()
        .filter(
            ChapterDownload::requested_by_user_id.eq(Some(user.id))
                & ChapterDownload::chapter_id.is_in(chapter_ids),
        )
        .exists()
        .await
}

fn build_chapter_acquisition_entry(
    manga: &Manga,
    source_lang: Option<&str>,
    chapter: &Chapter,
) -> OpdsAcquisitionEntry {
    let download = chapter.download.as_ref();
    let is_ready = download.is_some_and(|item| {
        item.status == DownloadStatus::Completed
            && item
                .storage_path
                .as_deref()
                .is_some_and(DownloadManager::is_safe_cbz_relative_path)
    });

    let mut summary_parts = Vec::new();
    match download {
        Some(item) if is_ready => {
            summary_parts.push("CBZ pronto".to_owned());
            if item.total_pages > 0 {
                summary_parts.push(format!("{} páginas", item.total_pages));
            }
            if let Some(size) = item.file_size_bytes.filter(|&bytes| bytes > 0) {
                summary_parts.push(format_size_human(size as u64));
            }
        }
        Some(item) if item.status.is_active() => {
            if item.total_pages > 0 {
                summary_parts.push(format!(
                    "Gerando CBZ ({}/{} páginas)...",
                    item.downloaded_pages, item.total_pages
                ));
            } else {
                summary_parts.push("Gerando CBZ na fila...".to_owned());
            }
        }
        Some(item) if item.status == DownloadStatus::Failed => {
            summary_parts.push("Falha anterior · toque para tentar novamente".to_owned());
        }
        _ => {
            summary_parts.push("Sob demanda".to_owned());
            if let Some(pages) = chapter.page_count.filter(|&count| count > 0) {
                summary_parts.push(format!("{pages} páginas"));
            }
        }
    }

    if let Some(scanlator) = chapter
        .scanlator
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        summary_parts.push(scanlator.trim().to_owned());
    }

    OpdsAcquisitionEntry {
        id: stable_chapter_urn(manga, chapter),
        title: chapter.name.clone(),
        updated: chapter_updated_timestamp(chapter),
        summary: Some(summary_parts.join(" · ")),
        author: manga.author.clone(),
        language: source_lang.map(str::to_owned),
        acquisition_href: format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, chapter.id),
        file_size_bytes: is_ready
            .then(|| download.and_then(|item| item.file_size_bytes))
            .flatten(),
        cover_href: manga
            .remote_id
            .as_ref()
            .map(|_| format!("/opds/covers/{}", manga.id)),
    }
}

fn build_ready_acquisition_entry(download: &ChapterDownload) -> OpdsAcquisitionEntry {
    let manga = &download.chapter.manga;
    let title = format!("{} — {}", manga.title, download.chapter.name);

    let mut parts = vec!["CBZ pronto".to_owned()];
    if download.total_pages > 0 {
        parts.push(format!("{} páginas", download.total_pages));
    }
    if let Some(size) = download.file_size_bytes.filter(|&bytes| bytes > 0) {
        parts.push(format_size_human(size as u64));
    }
    if let Some(scanlator) = download
        .chapter
        .scanlator
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        parts.push(scanlator.trim().to_owned());
    }

    OpdsAcquisitionEntry {
        id: stable_chapter_urn(manga, &download.chapter),
        title,
        updated: download
            .completed_at
            .unwrap_or(download.updated_at)
            .to_string(),
        summary: Some(parts.join(" · ")),
        author: manga.author.clone(),
        language: Some(manga.source.lang.clone()),
        acquisition_href: format!("/opds/chapters/{}.cbz", download.id),
        file_size_bytes: download.file_size_bytes,
        cover_href: manga
            .remote_id
            .as_ref()
            .map(|_| format!("/opds/covers/{}", manga.id)),
    }
}

fn stable_manga_urn(manga: &Manga) -> String {
    match manga
        .remote_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(remote_id) => format!("urn:mangahub:opds:manga:{}:{remote_id}", manga.source_id),
        None => format!("urn:mangahub:opds:manga:id:{}", manga.id),
    }
}

fn stable_chapter_urn(manga: &Manga, chapter: &Chapter) -> String {
    let identity = DownloadManager::chapter_identity_key(
        manga.source_id,
        manga.remote_id.as_deref(),
        chapter.remote_id.as_deref(),
        chapter.id,
    );
    format!("urn:mangahub:opds:chapter:{identity}")
}

fn chapter_updated_timestamp(chapter: &Chapter) -> String {
    if let Some(download) = chapter.download.as_ref()
        && let Some(completed_at) = download.completed_at
    {
        return completed_at.to_string();
    }

    chapter
        .uploaded_at
        .unwrap_or(chapter.updated_at)
        .to_string()
}

fn manga_matches_search(manga: &Manga, needle_lower: &str) -> bool {
    if manga.title.to_lowercase().contains(needle_lower) {
        return true;
    }
    if manga
        .author
        .as_deref()
        .is_some_and(|author| author.to_lowercase().contains(needle_lower))
    {
        return true;
    }
    if manga
        .artist
        .as_deref()
        .is_some_and(|artist| artist.to_lowercase().contains(needle_lower))
    {
        return true;
    }
    manga
        .genres
        .0
        .iter()
        .any(|genre| genre.to_lowercase().contains(needle_lower))
}

fn tracking_status_label(status: TrackingStatus) -> &'static str {
    match status {
        TrackingStatus::Reading => "Lendo",
        TrackingStatus::PlanToRead => "Planejo ler",
        TrackingStatus::Completed => "Concluído",
        TrackingStatus::OnHold => "Em pausa",
        TrackingStatus::Dropped => "Abandonado",
    }
}

fn publication_status_label(status: MangaStatus) -> &'static str {
    match status {
        MangaStatus::Ongoing => "Em andamento",
        MangaStatus::Completed => "Finalizado",
        MangaStatus::Hiatus => "Em hiato",
        MangaStatus::Cancelled => "Cancelado",
        MangaStatus::Licensed => "Licenciado",
        MangaStatus::PublishingFinished => "Publicação encerrada",
        MangaStatus::Unknown => "Status desconhecido",
    }
}

fn opds_page_size() -> usize {
    laravel::config()
        .section::<DownloadConfig>()
        .effective_opds_page_size()
}

fn xml_response(xml: String, kind: OpdsFeedKind) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, kind.content_type()),
            (header::CACHE_CONTROL, "private, no-cache"),
        ],
        xml,
    )
        .into_response()
}

fn current_rfc3339() -> String {
    laravel::now().timestamp().to_string()
}

fn encode_query_value(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push_str("%20"),
            other => {
                encoded.push_str(&format!("%{:02X}", other));
            }
        }
    }
    encoded
}

fn build_pending_release_acquisition_entry(
    manga: &Manga,
    source_lang: Option<&str>,
    pending: &PendingReleaseChapter,
    include_manga_title: bool,
) -> OpdsAcquisitionEntry {
    let chapter = &pending.chapter;
    let title = if include_manga_title {
        format!("{} — {}", manga.title, chapter.name)
    } else {
        chapter.name.clone()
    };

    let mut summary_parts = Vec::new();
    if pending.cbz_ready {
        summary_parts.push("CBZ pronto".to_owned());
        if let Some(size) = pending.file_size_bytes.filter(|&bytes| bytes > 0) {
            summary_parts.push(format_size_human(size as u64));
        }
    } else if matches!(
        pending.download_status,
        Some(DownloadStatus::Pending | DownloadStatus::Downloading)
    ) {
        summary_parts.push("Gerando CBZ na fila...".to_owned());
    } else {
        summary_parts.push("Novo lançamento · Sob demanda".to_owned());
    }

    if let Some(pages) = chapter.page_count.filter(|&count| count > 0) {
        summary_parts.push(format!("{pages} páginas"));
    }
    if let Some(scanlator) = chapter
        .scanlator
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        summary_parts.push(scanlator.trim().to_owned());
    }

    OpdsAcquisitionEntry {
        id: stable_chapter_urn(manga, chapter),
        title,
        updated: pending.release_timestamp.to_string(),
        summary: Some(summary_parts.join(" · ")),
        author: manga.author.clone(),
        language: source_lang.map(str::to_owned),
        acquisition_href: format!("/opds/mangas/{}/chapters/{}.cbz", manga.id, chapter.id),
        file_size_bytes: pending.file_size_bytes,
        cover_href: manga
            .remote_id
            .as_ref()
            .map(|_| format!("/opds/covers/{}", manga.id)),
    }
}

pub(crate) fn build_cbz_download_filename(
    manga_title: &str,
    chapter_name: &str,
    chapter_id: u64,
) -> String {
    let manga_slug = manga_title.ascii().slug();
    let chapter_slug = chapter_name.ascii().slug();
    let base = match (manga_slug.is_empty(), chapter_slug.is_empty()) {
        (false, false) => format!("{manga_slug}-{chapter_slug}"),
        (false, true) => format!("{manga_slug}-chapter-{chapter_id}"),
        (true, false) => chapter_slug,
        (true, true) => format!("chapter-{chapter_id}"),
    };

    let trimmed: String = base.chars().take(120).collect();
    format!("{trimmed}.cbz")
}

fn format_size_human(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    let value = bytes as f64;
    if value >= MIB {
        format!("{:.1} MB", value / MIB)
    } else if value >= KIB {
        format!("{:.0} KB", value / KIB)
    } else {
        format!("{bytes} B")
    }
}
