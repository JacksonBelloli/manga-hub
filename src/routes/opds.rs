use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::guards::OpdsBasicAuth;
use crate::http::handlers::opds;
use crate::http::middleware::opds_protocol;

pub fn routes(route: &mut Router) {
    route
        .prefix("/opds")
        .middleware((
            opds_protocol,
            Authenticate::via::<OpdsBasicAuth>(),
            Throttle::per_minute(120).bucket("opds"),
        ))
        .group(|route| {
            route.get("/", opds::root);
            route.get("/opensearch.xml", opds::opensearch);
            route.get("/library", opds::library);
            route.get("/search", opds::search);
            route.get("/recent", opds::recent);
            route.get("/releases", opds::releases);
            route.get("/releases/all", opds::releases_all);
            route.get("/releases/mangas/{manga}", opds::releases_manga);
            route.get("/mangas/{manga}", opds::manga);
            route.get("/mangas/{manga}/chapters/{filename}", opds::acquire_chapter);
            route.get("/covers/{manga}", opds::cover);
            route.get("/chapters/{filename}", opds::chapter);
        });
}
