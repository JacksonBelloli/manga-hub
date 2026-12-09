use laravel::prelude::*;

use crate::actions::reader::resolve_page_path;
use crate::http::handlers::covers::stream_image_response;
use crate::models::User;
use crate::services::catalog::{CatalogError, CatalogProvider, RemoteMangaRef};

const PAGE_CACHE_CONTROL: &str = "private, max-age=3600";

pub async fn show(
    Authenticated(_user): Authenticated<User>,
    Params((remote_id, chapter_remote_id, page_index)): Params<(String, String, usize)>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Response> {
    let manga_ref = RemoteMangaRef::new(provider.provider_id(), remote_id);

    let page_path = match resolve_page_path(
        &*provider,
        &manga_ref,
        &chapter_remote_id,
        page_index,
    )
    .await
    {
        Ok(path) => path,
        Err(CatalogError::NotFound { .. }) => {
            laravel::abort!(404, "Página do capítulo não encontrada.")
        }
        Err(error) => return Err(error.into()),
    };

    let stream = match provider.fetch_page_image(&page_path).await {
        Ok(stream) => stream,
        Err(CatalogError::NotFound { .. }) => {
            laravel::abort!(404, "Imagem da página indisponível.")
        }
        Err(error) => return Err(error.into()),
    };

    Ok(stream_image_response(stream, PAGE_CACHE_CONTROL))
}
