use laravel::auth::Auth;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

use crate::config::mangahub::MangaHubConfig;
use crate::http::handlers::library_entries;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct RegisterInput {
    #[validate(required, max_length(255))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    pub email: String,
    #[validate(required, password)]
    pub password: Password,
}

pub async fn create(config: Section<MangaHubConfig>) -> laravel::Result<Page> {
    if !config.allow_registration {
        laravel::abort!(403, "Registration is currently disabled.");
    }

    Ok(inertia::render("Auth/Register", props! {}))
}

pub async fn store(
    config: Section<MangaHubConfig>,
    auth: Auth<User>,
    request: Request,
) -> laravel::Result<Redirect> {
    if !config.allow_registration {
        laravel::abort!(403, "Registration is currently disabled.");
    }

    let form = request.validate::<RegisterInput>().await?;

    let user = create!(User {
        name: &form.name,
        email: &form.email,
        password: &form.password,
    })
    .await?;

    auth.login(&user).await?;
    tracing::info!(user.id = user.id, "User registered");

    Ok(redirect!(library_entries::index))
}
