use laravel::http::{Next, Request, Response, StatusCode, header, middleware};
use laravel::prelude::*;

use crate::config::mangahub::MangaHubConfig;

#[middleware]
pub async fn opds_protocol(request: Request, next: Next) -> Response {
    let require_https = {
        let config = laravel::config();
        config.section::<MangaHubConfig>().should_require_opds_https()
    };

    if require_https && !request.is_secure() {
        return (
            StatusCode::FORBIDDEN,
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            "HTTPS is required to access the OPDS catalog.",
        )
            .into_response();
    }

    let response = next.run(request).await;

    let is_login_redirect = response.status().is_redirection()
        && response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|location| location.ends_with("/login"));

    if response.status() == StatusCode::UNAUTHORIZED || is_login_redirect {
        return (
            StatusCode::UNAUTHORIZED,
            [
                (
                    header::WWW_AUTHENTICATE,
                    "Basic realm=\"MangaHub OPDS\", charset=\"UTF-8\"",
                ),
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            "Authentication required",
        )
            .into_response();
    }

    response.with_header("x-content-type-options", "nosniff")
}
