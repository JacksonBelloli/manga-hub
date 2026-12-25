use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::library::add_to_library;
use crate::models::{LibraryEntry, LibraryEntryPolicy, Manga, MangaStatus, TrackingStatus, User};
use crate::services::catalog::{CatalogError, CatalogProvider, RemoteMangaRef};

#[laravel::query]
#[derive(Serialize)]
pub struct LibraryFilters {
    pub status: Option<TrackingStatus>,
    #[default]
    #[validate(max_length(120))]
    pub q: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLibraryEntryInput {
    #[validate(required, max_length(128))]
    pub remote_id: String,
    #[serde(default)]
    pub tracking_status: TrackingStatus,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateLibraryEntryInput {
    pub tracking_status: TrackingStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryItemView {
    entry_id: u64,
    manga_id: u64,
    remote_id: Option<String>,
    title: String,
    source_name: String,
    cover_url: Option<String>,
    publication_status: MangaStatus,
    tracking_status: TrackingStatus,
    tracking_enabled: bool,
    tracking_configured: bool,
    pending_releases_count: usize,
    added_at: String,
    last_updated_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusCounts {
    all: usize,
    reading: usize,
    plan_to_read: usize,
    completed: usize,
    on_hold: usize,
    dropped: usize,
}

#[laravel::auth::page(home)]
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<LibraryFilters>,
) -> laravel::Result<Page> {
    let entries = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .with(LibraryEntry::manga.with(Manga::source))
        .order_by(LibraryEntry::updated_at.desc())
        .order_by(LibraryEntry::id.desc())
        .get()
        .await?;

    let mut counts = StatusCounts {
        all: entries.len(),
        reading: 0,
        plan_to_read: 0,
        completed: 0,
        on_hold: 0,
        dropped: 0,
    };

    for entry in &entries {
        match entry.tracking_status {
            TrackingStatus::Reading => counts.reading += 1,
            TrackingStatus::PlanToRead => counts.plan_to_read += 1,
            TrackingStatus::Completed => counts.completed += 1,
            TrackingStatus::OnHold => counts.on_hold += 1,
            TrackingStatus::Dropped => counts.dropped += 1,
        }
    }

    let search_lower = filters.q.trim().to_lowercase();

    let releases_overview = crate::services::releases::ReleasesQuery::user_overview(user.id).await?;
    let tracking_by_manga: std::collections::HashMap<u64, (bool, bool, usize)> = releases_overview
        .all_mangas
        .into_iter()
        .map(|item| {
            (
                item.manga.id,
                (
                    item.entry.tracking_enabled,
                    item.entry.tracking_initialized_at.is_some(),
                    item.pending_count,
                ),
            )
        })
        .collect();

    let items: Vec<LibraryItemView> = entries
        .into_iter()
        .filter(|entry| {
            filters
                .status
                .is_none_or(|status| entry.tracking_status == status)
        })
        .filter(|entry| {
            search_lower.is_empty()
                || entry.manga.title.to_lowercase().contains(&search_lower)
                || entry
                    .manga
                    .source
                    .name
                    .to_lowercase()
                    .contains(&search_lower)
        })
        .map(|entry| {
            let (tracking_enabled, tracking_configured, pending_releases_count) = tracking_by_manga
                .get(&entry.manga_id)
                .copied()
                .unwrap_or((
                    entry.tracking_enabled,
                    entry.tracking_initialized_at.is_some(),
                    0,
                ));

            LibraryItemView {
                entry_id: entry.id,
                manga_id: entry.manga_id,
                remote_id: entry.manga.remote_id.clone(),
                title: entry.manga.title.clone(),
                source_name: entry.manga.source.name.clone(),
                cover_url: entry.manga.cover_url.clone(),
                publication_status: entry.manga.status,
                tracking_status: entry.tracking_status,
                tracking_enabled,
                tracking_configured,
                pending_releases_count,
                added_at: entry.added_at.to_string(),
                last_updated_at: entry
                    .last_updated_at
                    .or(entry.manga.metadata_synced_at)
                    .map(|timestamp| timestamp.to_string()),
            }
        })
        .collect();

    Ok(inertia::render(
        "Library/Index",
        props! {
            items,
            counts,
            filters,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    provider: Inject<dyn CatalogProvider>,
    Valid(input): Valid<StoreLibraryEntryInput>,
) -> laravel::Result<Redirect> {
    let reference = RemoteMangaRef::new(provider.provider_id(), &input.remote_id);

    let details = match provider.get_manga(&reference).await {
        Ok(details) => details,
        Err(CatalogError::NotFound { .. }) => {
            laravel::abort!(404, "Mangá não encontrado na fonte.")
        }
        Err(error) => {
            laravel::report(error);
            inertia::flash(
                "error",
                "Não foi possível consultar a fonte no momento. Tente novamente em instantes.",
            )?;
            return Ok(Redirect::back());
        }
    };

    add_to_library(&user, &details, input.tracking_status).await?;
    tracing::info!(
        user.id = user.id,
        remote_id = %details.remote_id,
        "Added manga to personal library"
    );

    inertia::flash("toast", format!("\"{}\" adicionado à biblioteca.", details.title))?;

    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut entry: LibraryEntry,
    Valid(input): Valid<UpdateLibraryEntryInput>,
) -> laravel::Result<Redirect> {
    user.authorize(LibraryEntryPolicy::update, &entry).await?;

    update!(entry {
        tracking_status: input.tracking_status,
        last_updated_at: laravel::now(),
    })
    .await?;

    inertia::flash("toast", "Estado de acompanhamento atualizado.")?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    entry: LibraryEntry,
) -> laravel::Result<Redirect> {
    user.authorize(LibraryEntryPolicy::delete, &entry).await?;

    entry.delete().await?;
    inertia::flash("toast", "Mangá removido da biblioteca.")?;

    Ok(Redirect::back())
}
