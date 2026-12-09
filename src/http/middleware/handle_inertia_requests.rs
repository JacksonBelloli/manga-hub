use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::config::mangahub::MangaHubConfig;
use crate::models::User;

#[derive(Serialize)]
struct AuthUser {
    id: u64,
    name: String,
    email: String,
}

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user = request.user::<User>().await?.map(|user| AuthUser {
            id: user.id,
            name: user.name,
            email: user.email,
        });

        let config = laravel::config();
        let allow_registration = config.section::<MangaHubConfig>().allow_registration;

        Ok(props! {
            name => config.app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            auth => user,
            allowRegistration => allow_registration,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(false)
    }
}
