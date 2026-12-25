use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    auth, catalog, chapter_pages, covers, download_cancellations, download_files, download_retries,
    downloads, library_entries, mangas, opds_credentials, reader, releases, sources, tracking,
};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::sessions::create);
        route.post("/login", auth::sessions::store);
        route.get("/register", auth::registrations::create);
        route.post("/register", auth::registrations::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", library_entries::index);
        route.post("/library", library_entries::store);
        route.patch("/library/{library_entry}", library_entries::update);
        route.patch("/library/{library_entry}/tracking", tracking::update);
        route.delete("/library/{library_entry}", library_entries::destroy);

        route.get("/releases", releases::index);
        route
            .post("/releases/refresh", releases::refresh_all)
            .middleware(Throttle::per_minute(5).bucket("releases-refresh"));
        route
            .post("/releases/mangas/{manga}/refresh", releases::refresh_manga)
            .middleware(Throttle::per_minute(15).bucket("releases-refresh-one"));
        route.post(
            "/releases/chapters/{chapter}/restore",
            releases::restore_chapter,
        );

        route.get("/catalog", catalog::index);
        route.get("/mangas/{remote_id}", mangas::show);
        route.get("/mangas/{remote_id}/chapters/{chapter_remote_id}", reader::show);
        route.get(
            "/mangas/{remote_id}/chapters/{chapter_remote_id}/pages/{page_index}",
            chapter_pages::show,
        );

        route.get("/downloads", downloads::index);
        route.post("/downloads", downloads::store);
        route.post(
            "/downloads/{chapter_download}/cancel",
            download_cancellations::store,
        );
        route.post(
            "/downloads/{chapter_download}/retry",
            download_retries::store,
        );
        route.get("/downloads/{chapter_download}/file", download_files::show);
        route.delete("/downloads/{chapter_download}", downloads::destroy);

        route.get("/sources", sources::index);
        route.patch("/sources/{source}", sources::update);

        route.get("/settings/opds", opds_credentials::show);
        route.post("/settings/opds", opds_credentials::store);
        route.delete("/settings/opds", opds_credentials::destroy);

        route.get("/covers/{remote_id}", covers::show);

        route.post("/logout", auth::sessions::destroy);
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
