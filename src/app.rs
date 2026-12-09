use std::sync::Arc;

use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::mangahub::MangaHubConfig;
use crate::config::services::SuwayomiConfig;
use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;
use crate::routes;
use crate::services::catalog::CatalogProvider;
use crate::services::suwayomi::SuwayomiProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(|app| {
            app.singleton_as(async |app| {
                let config = app.config().section::<SuwayomiConfig>();

                Ok(Arc::new(SuwayomiProvider::from_config(config)) as Arc<dyn CatalogProvider>)
            });
        })
        .with_errors(|errors, _| {
            errors.dont_flash(["suwayomi_auth_password"]);
            errors.respond(|response, _error, _request| {
                response.with_header("cache-control", "no-store")
            });
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::opds::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            let trusted = config.section::<MangaHubConfig>().trusted_proxies_list();
            if !trusted.is_empty() {
                middleware.trust_proxies(trusted);
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
