use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::library::sync_sources;
use crate::models::Source;
use crate::services::catalog::{CatalogProvider, ProviderHealth, RemoteExtension};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceItemView {
    id: u64,
    provider: String,
    external_id: String,
    name: String,
    lang: String,
    is_enabled: bool,
    is_nsfw: bool,
    supports_latest: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSourceInput {
    pub is_enabled: bool,
}

pub async fn index(provider: Inject<dyn CatalogProvider>) -> laravel::Result<Page> {
    let provider_id = provider.provider_id().to_owned();

    let (health, provider_error) = match provider.health_check().await {
        Ok(health) => (health, None),
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);
            (
                ProviderHealth {
                    provider: provider_id.clone(),
                    reachable: false,
                    version: None,
                    build_type: None,
                },
                Some(message),
            )
        }
    };

    if !health.reachable {
        let cached_sources: Vec<SourceItemView> = Source::query()
            .filter(Source::provider.eq(&provider_id))
            .order_by(Source::name.asc())
            .get()
            .await?
            .into_iter()
            .map(|source| SourceItemView {
                id: source.id,
                provider: source.provider,
                external_id: source.external_id,
                name: source.name,
                lang: source.lang,
                is_enabled: source.is_enabled,
                is_nsfw: source.is_nsfw,
                supports_latest: false,
            })
            .collect();

        return Ok(inertia::render(
            "Sources/Index",
            props! {
                health,
                providerError => provider_error,
                extensions => Vec::<RemoteExtension>::new(),
                sources => cached_sources,
            },
        ));
    }

    let extensions = match provider.list_extensions().await {
        Ok(list) => list,
        Err(error) => {
            laravel::report(error);
            Vec::new()
        }
    };

    let (sources, sources_error) = match provider.list_sources().await {
        Ok(remote_sources) => {
            let local_sources = sync_sources(&provider_id, &remote_sources).await?;
            let views = remote_sources
                .into_iter()
                .zip(local_sources)
                .map(|(remote, local)| SourceItemView {
                    id: local.id,
                    provider: local.provider,
                    external_id: local.external_id,
                    name: local.name,
                    lang: local.lang,
                    is_enabled: local.is_enabled,
                    is_nsfw: local.is_nsfw,
                    supports_latest: remote.supports_latest,
                })
                .collect();

            (views, None)
        }
        Err(error) => {
            let message = error.to_string();
            laravel::report(error);
            (Vec::new(), Some(message))
        }
    };

    Ok(inertia::render(
        "Sources/Index",
        props! {
            health,
            providerError => sources_error,
            extensions,
            sources,
        },
    ))
}

pub async fn update(
    mut source: Source,
    Valid(input): Valid<UpdateSourceInput>,
) -> laravel::Result<Redirect> {
    update!(source {
        is_enabled: input.is_enabled,
    })
    .await?;

    let status_text = if source.is_enabled {
        format!("Fonte \"{}\" ativada para busca.", source.name)
    } else {
        format!("Fonte \"{}\" desativada para busca.", source.name)
    };

    inertia::flash("toast", status_text)?;

    Ok(Redirect::back())
}
