use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::reader::load_chapter_pages;
use crate::models::User;
use crate::services::catalog::{CatalogError, CatalogProvider, RemoteChapter, RemoteMangaRef};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReaderMangaView {
    remote_id: String,
    title: String,
    source_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReaderChapterView {
    remote_id: String,
    name: String,
    chapter_number: Option<f64>,
    scanlator: Option<String>,
    source_order: i64,
    page_count: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AdjacentChapterView {
    remote_id: String,
    name: String,
    chapter_number: Option<f64>,
}

pub async fn show(
    Authenticated(_user): Authenticated<User>,
    Params((remote_id, chapter_remote_id)): Params<(String, String)>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Page> {
    let provider_id = provider.provider_id().to_owned();
    let manga_ref = RemoteMangaRef::new(&provider_id, &remote_id);

    let manga = match provider.get_manga(&manga_ref).await {
        Ok(details) => details,
        Err(CatalogError::NotFound { .. }) => laravel::abort!(404, "Mangá não encontrado."),
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);
            return Ok(render_error(None, message));
        }
    };

    let manga_view = ReaderMangaView {
        remote_id: manga.remote_id.clone(),
        title: manga.title.clone(),
        source_name: manga
            .source_name
            .clone()
            .unwrap_or_else(|| manga.source_external_id.clone()),
    };

    let chapter_pages = match load_chapter_pages(
        &*provider,
        &manga_ref,
        Some(&manga.source_external_id),
        &chapter_remote_id,
    )
    .await
    {
        Ok(pages) => pages,
        Err(CatalogError::NotFound { .. }) => {
            laravel::abort!(404, "Capítulo não encontrado para esta obra.")
        }
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);
            return Ok(render_error(Some(manga_view), message));
        }
    };

    let chapters = match provider.list_chapters(&manga_ref).await {
        Ok(list) => list,
        Err(error) => {
            laravel::report(error);
            Vec::new()
        }
    };

    let (previous_chapter, next_chapter) = find_adjacent_chapters(&chapters, &chapter_remote_id);

    let page_count = chapter_pages.page_paths.len();
    let pages: Vec<String> = (0..page_count)
        .map(|index| format!("/mangas/{remote_id}/chapters/{chapter_remote_id}/pages/{index}"))
        .collect();

    let chapter_view = ReaderChapterView {
        remote_id: chapter_pages.chapter.remote_id,
        name: chapter_pages.chapter.name,
        chapter_number: chapter_pages.chapter.chapter_number,
        scanlator: chapter_pages.chapter.scanlator,
        source_order: chapter_pages.chapter.source_order,
        page_count,
    };

    Ok(inertia::render(
        "Reader/Show",
        props! {
            manga => Some(manga_view),
            chapter => Some(chapter_view),
            pages,
            previousChapter => previous_chapter,
            nextChapter => next_chapter,
            providerError => Option::<String>::None,
        },
    ))
}

fn render_error(manga: Option<ReaderMangaView>, message: String) -> Page {
    inertia::render(
        "Reader/Show",
        props! {
            manga,
            chapter => Option::<ReaderChapterView>::None,
            pages => Vec::<String>::new(),
            previousChapter => Option::<AdjacentChapterView>::None,
            nextChapter => Option::<AdjacentChapterView>::None,
            providerError => Some(message),
        },
    )
}

fn find_adjacent_chapters(
    chapters: &[RemoteChapter],
    current_remote_id: &str,
) -> (Option<AdjacentChapterView>, Option<AdjacentChapterView>) {
    // Chapters arrive sorted newest-first (descending source_order):
    // index - 1 is the next (newer) chapter; index + 1 is the previous (older) chapter.
    let Some(position) = chapters
        .iter()
        .position(|chapter| chapter.remote_id == current_remote_id)
    else {
        return (None, None);
    };

    let next = position.checked_sub(1).and_then(|idx| chapters.get(idx)).map(|ch| {
        AdjacentChapterView {
            remote_id: ch.remote_id.clone(),
            name: ch.name.clone(),
            chapter_number: ch.chapter_number,
        }
    });

    let previous = chapters.get(position + 1).map(|ch| AdjacentChapterView {
        remote_id: ch.remote_id.clone(),
        name: ch.name.clone(),
        chapter_number: ch.chapter_number,
    });

    (previous, next)
}
