use std::collections::HashSet;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::library::sync_sources;
use crate::models::{LibraryEntry, User};
use crate::services::catalog::{
    CatalogMangaSummary, CatalogProvider, RemoteMangaStatus, SourceSearchFailure, SourceSearchMode,
    SourceSearchQuery,
};

const MAX_MULTI_SOURCE_FANOUT: usize = 6;

#[laravel::query]
#[derive(Serialize)]
pub struct CatalogFilters {
    #[default]
    #[validate(max_length(120))]
    pub q: String,
    pub source: Option<String>,
    #[default]
    pub mode: String,
    #[default = 1]
    #[validate(min_value(1))]
    pub page: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceOptionView {
    external_id: String,
    name: String,
    lang: String,
    is_enabled: bool,
    supports_latest: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogCardView {
    remote_id: String,
    external_id: String,
    title: String,
    source_external_id: String,
    source_name: String,
    author: Option<String>,
    description: Option<String>,
    status: RemoteMangaStatus,
    cover_url: Option<String>,
    in_library: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogResultsView {
    items: Vec<CatalogCardView>,
    page: u32,
    has_next_page: bool,
    failures: Vec<SourceSearchFailure>,
    searched_source_count: usize,
    truncated_sources: bool,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<CatalogFilters>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Page> {
    let provider_id = provider.provider_id().to_owned();
    let trimmed_query = filters.q.trim().to_owned();
    let selected_source = filters
        .source
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "all")
        .map(str::to_owned);

    let remote_sources = match provider.list_sources().await {
        Ok(sources) => sources,
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);

            return Ok(inertia::render(
                "Catalog/Index",
                props! {
                    filters,
                    sources => Vec::<SourceOptionView>::new(),
                    results => Option::<CatalogResultsView>::None,
                    providerError => Some(message),
                    searchError => Option::<String>::None,
                },
            ));
        }
    };

    let local_sources = sync_sources(&provider_id, &remote_sources).await?;

    let source_options: Vec<SourceOptionView> = remote_sources
        .iter()
        .zip(local_sources.iter())
        .map(|(remote, local)| SourceOptionView {
            external_id: local.external_id.clone(),
            name: local.name.clone(),
            lang: local.lang.clone(),
            is_enabled: local.is_enabled,
            supports_latest: remote.supports_latest,
        })
        .collect();

    let library_remote_ids = load_user_library_remote_ids(&user).await?;

    let (results, search_error) = if let Some(source_id) = selected_source.as_deref() {
        let mode = resolve_source_mode(&filters.mode, &trimmed_query);
        let search_query = SourceSearchQuery {
            source_external_id: source_id.to_owned(),
            mode,
            query: (!trimmed_query.is_empty()).then(|| trimmed_query.clone()),
            page: filters.page,
        };

        match provider.search_source(&search_query).await {
            Ok(page) => (
                Some(CatalogResultsView {
                    items: map_cards(page.items, &source_options, &library_remote_ids),
                    page: page.page,
                    has_next_page: page.has_next_page,
                    failures: Vec::new(),
                    searched_source_count: 1,
                    truncated_sources: false,
                }),
                None,
            ),
            Err(error) => {
                let message = error.to_string();
                laravel::report(error);
                (None, Some(message))
            }
        }
    } else if !trimmed_query.is_empty() {
        let enabled_ids: Vec<String> = source_options
            .iter()
            .filter(|source| source.is_enabled)
            .map(|source| source.external_id.clone())
            .collect();

        let truncated_sources = enabled_ids.len() > MAX_MULTI_SOURCE_FANOUT;
        let target_ids: Vec<String> = enabled_ids
            .into_iter()
            .take(MAX_MULTI_SOURCE_FANOUT)
            .collect();

        if target_ids.is_empty() {
            (
                Some(CatalogResultsView {
                    items: Vec::new(),
                    page: filters.page,
                    has_next_page: false,
                    failures: Vec::new(),
                    searched_source_count: 0,
                    truncated_sources: false,
                }),
                None,
            )
        } else {
            let searched_source_count = target_ids.len();
            let multi = provider
                .search_sources(&target_ids, &trimmed_query, filters.page)
                .await;

            (
                Some(CatalogResultsView {
                    items: map_cards(multi.items, &source_options, &library_remote_ids),
                    page: filters.page,
                    has_next_page: multi.has_next_page,
                    failures: multi.failures,
                    searched_source_count,
                    truncated_sources,
                }),
                None,
            )
        }
    } else {
        (None, None)
    };

    Ok(inertia::render(
        "Catalog/Index",
        props! {
            filters,
            sources => source_options,
            results,
            providerError => Option::<String>::None,
            searchError => search_error,
        },
    ))
}

fn resolve_source_mode(raw_mode: &str, query: &str) -> SourceSearchMode {
    if !query.is_empty() {
        return SourceSearchMode::Search;
    }

    match raw_mode {
        "latest" => SourceSearchMode::Latest,
        _ => SourceSearchMode::Popular,
    }
}

fn map_cards(
    items: Vec<CatalogMangaSummary>,
    sources: &[SourceOptionView],
    library_remote_ids: &HashSet<String>,
) -> Vec<CatalogCardView> {
    items
        .into_iter()
        .map(|item| {
            let source_name = item
                .source_name
                .or_else(|| {
                    sources
                        .iter()
                        .find(|source| source.external_id == item.source_external_id)
                        .map(|source| source.name.clone())
                })
                .unwrap_or_else(|| item.source_external_id.clone());

            let in_library = library_remote_ids.contains(&item.remote_id);
            let cover_url = item.cover_key.map(|key| format!("/covers/{key}"));

            CatalogCardView {
                remote_id: item.remote_id,
                external_id: item.external_id,
                title: item.title,
                source_external_id: item.source_external_id,
                source_name,
                author: item.author,
                description: item.description,
                status: item.status,
                cover_url,
                in_library,
            }
        })
        .collect()
}

async fn load_user_library_remote_ids(user: &User) -> laravel::Result<HashSet<String>> {
    let entries = LibraryEntry::query()
        .filter(LibraryEntry::user_id.eq(user.id))
        .with(LibraryEntry::manga)
        .get()
        .await?;

    Ok(entries
        .into_iter()
        .filter_map(|entry| entry.manga.remote_id.clone())
        .collect())
}
