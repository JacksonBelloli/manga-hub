use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::services::catalog::{CatalogProvider, CoverStream, RemoteMangaRef};

const COVER_CACHE_CONTROL: &str = "public, max-age=86400, stale-while-revalidate=604800";
const IMAGE_CSP: &str = "default-src 'none'; sandbox";

pub async fn show(
    Params(remote_id): Params<String>,
    provider: Inject<dyn CatalogProvider>,
) -> laravel::Result<Response> {
    let reference = RemoteMangaRef::new(provider.provider_id(), remote_id);
    let cover = provider.fetch_cover(&reference).await?;

    Ok(stream_image_response(cover, COVER_CACHE_CONTROL))
}

pub(crate) fn stream_image_response(cover: CoverStream, cache_control: &'static str) -> Response {
    match cover {
        CoverStream::Streamed {
            content_type,
            response,
        } => {
            let safe_type = safe_image_content_type(&content_type);
            Streamed::channel(async move |sender| {
                let mut chunks = response.chunks();

                while let Some(chunk) = chunks.try_next().await? {
                    sender.send(chunk).await?;
                }

                Ok(())
            })
            .content_type(safe_type)
            .with_headers([
                ("cache-control", cache_control),
                ("x-content-type-options", "nosniff"),
                ("content-security-policy", IMAGE_CSP),
            ])
            .into_response()
        }
        CoverStream::Bytes {
            content_type,
            bytes,
        } => {
            let safe_type = safe_image_content_type(&content_type);
            bytes.with_headers([
                ("content-type", safe_type),
                ("cache-control", cache_control),
                ("x-content-type-options", "nosniff"),
                ("content-security-policy", IMAGE_CSP),
            ])
        }
    }
}

fn safe_image_content_type(raw: &str) -> &'static str {
    let mime = raw.split(';').next().unwrap_or_default().trim();

    if mime.eq_ignore_ascii_case("image/jpeg") || mime.eq_ignore_ascii_case("image/jpg") {
        "image/jpeg"
    } else if mime.eq_ignore_ascii_case("image/png") {
        "image/png"
    } else if mime.eq_ignore_ascii_case("image/webp") {
        "image/webp"
    } else if mime.eq_ignore_ascii_case("image/gif") {
        "image/gif"
    } else if mime.eq_ignore_ascii_case("image/avif") {
        "image/avif"
    } else {
        "application/octet-stream"
    }
}
