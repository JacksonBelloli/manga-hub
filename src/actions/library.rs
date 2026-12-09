use laravel::db::Json;
use laravel::model::{create, update};

use crate::models::{LibraryEntry, Manga, MangaStatus, Source, TrackingStatus, User};
use crate::services::catalog::{RemoteMangaDetails, RemoteSource};

pub async fn sync_sources(
    provider_id: &str,
    remote_sources: &[RemoteSource],
) -> laravel::Result<Vec<Source>> {
    let mut synced = Vec::with_capacity(remote_sources.len());

    for remote in remote_sources {
        let existing = Source::first_where(
            Source::provider.eq(provider_id) & Source::external_id.eq(&remote.external_id),
        )
        .await?;

        let source = match existing {
            Some(mut source) => {
                if source.name != remote.display_name
                    || source.lang != remote.lang
                    || source.is_nsfw != remote.is_nsfw
                {
                    update!(source {
                        name: &remote.display_name,
                        lang: &remote.lang,
                        is_nsfw: remote.is_nsfw,
                    })
                    .await?;
                }
                source
            }
            None => {
                create!(Source {
                    provider: provider_id,
                    external_id: &remote.external_id,
                    name: &remote.display_name,
                    lang: &remote.lang,
                    is_enabled: true,
                    is_nsfw: remote.is_nsfw,
                })
                .await?
            }
        };

        synced.push(source);
    }

    Ok(synced)
}

pub async fn ensure_source_and_manga(
    details: &RemoteMangaDetails,
) -> laravel::Result<(Source, Manga)> {
    let source = find_or_create_source(details).await?;
    let manga = upsert_manga(&source, details).await?;

    Ok((source, manga))
}

pub async fn add_to_library(
    user: &User,
    details: &RemoteMangaDetails,
    tracking_status: TrackingStatus,
) -> laravel::Result<LibraryEntry> {
    let (_source, manga) = ensure_source_and_manga(details).await?;

    let existing = LibraryEntry::first_where(
        LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(manga.id),
    )
    .await?;

    let now = laravel::now();

    match existing {
        Some(mut entry) => {
            update!(entry {
                tracking_status,
                last_updated_at: now,
            })
            .await?;

            Ok(entry)
        }
        None => {
            create!(LibraryEntry {
                user: user,
                manga: &manga,
                tracking_status,
                added_at: &now,
                last_updated_at: &now,
            })
            .await
        }
    }
}

async fn find_or_create_source(details: &RemoteMangaDetails) -> laravel::Result<Source> {
    let existing = Source::first_where(
        Source::provider.eq(&details.provider) & Source::external_id.eq(&details.source_external_id),
    )
    .await?;

    if let Some(source) = existing {
        return Ok(source);
    }

    let name = details
        .source_name
        .as_deref()
        .unwrap_or(&details.source_external_id);

    create!(Source {
        provider: &details.provider,
        external_id: &details.source_external_id,
        name,
    })
    .await
}

async fn upsert_manga(source: &Source, details: &RemoteMangaDetails) -> laravel::Result<Manga> {
    let existing = Manga::first_where(
        Manga::source_id.eq(source.id) & Manga::external_id.eq(&details.external_id),
    )
    .await?;

    let status = MangaStatus::from(details.status);
    let cover_url = details
        .cover_key
        .as_deref()
        .map(|key| format!("/covers/{key}"));
    let genres = Json(details.genres.clone());
    let synced_at = laravel::now();

    match existing {
        Some(mut manga) => {
            update!(manga {
                remote_id: Some(details.remote_id.clone()),
                title: &details.title,
                author: details.author.clone(),
                artist: details.artist.clone(),
                description: details.description.clone(),
                status,
                genres,
                cover_url,
                source_url: details.source_url.clone(),
                metadata_synced_at: synced_at,
            })
            .await?;

            Ok(manga)
        }
        None => {
            create!(Manga {
                source: source,
                external_id: &details.external_id,
                remote_id: Some(details.remote_id.clone()),
                title: &details.title,
                author: details.author.clone(),
                artist: details.artist.clone(),
                description: details.description.clone(),
                status,
                genres,
                cover_url,
                source_url: details.source_url.clone(),
                metadata_synced_at: synced_at,
            })
            .await
        }
    }
}
