use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str as lstr;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::config::mangahub::MangaHubConfig;
use crate::models::{OpdsCredential, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreOpdsCredentialInput {
    #[transform(lowercase)]
    #[validate(
        required,
        min_length(3),
        max_length(64),
        regex(r"\A[a-z0-9][a-z0-9._-]{2,63}\z").message(
            "Use apenas letras minúsculas, números, ponto, hífen ou sublinhado (mínimo 3 caracteres)."
        )
    )]
    pub username: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpdsCredentialView {
    username: String,
    last_used_at: Option<String>,
    updated_at: String,
}

pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let credential = OpdsCredential::first_where(OpdsCredential::user_id.eq(user.id))
        .await?
        .map(|entry| OpdsCredentialView {
            username: entry.username,
            last_used_at: entry.last_used_at.map(|ts| ts.to_string()),
            updated_at: entry.updated_at.to_string(),
        });

    let require_https = laravel::config()
        .section::<MangaHubConfig>()
        .should_require_opds_https();

    let opds_url = format!("{}/opds", request.origin().trim_end_matches('/'));
    let suggested_username = credential
        .as_ref()
        .map(|entry| entry.username.clone())
        .unwrap_or_else(|| suggest_username(&user));

    Ok(inertia::render(
        "Opds/Index",
        props! {
            credential,
            opdsUrl => opds_url,
            requireHttps => require_https,
            suggestedUsername => suggested_username,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreOpdsCredentialInput>,
) -> laravel::Result<Redirect> {
    let taken_by_other = OpdsCredential::query()
        .filter(
            OpdsCredential::username.eq(&input.username) & !OpdsCredential::user_id.eq(user.id),
        )
        .exists()
        .await?;

    if taken_by_other {
        invalid!(username => "Este nome de usuário OPDS já está em uso.");
    }

    let plain_secret = lstr::random(24);
    let existing = OpdsCredential::first_where(OpdsCredential::user_id.eq(user.id)).await?;

    match existing {
        Some(mut credential) => {
            update!(credential {
                username: &input.username,
                password_hash: &plain_secret,
                last_used_at: None::<Timestamp>,
            })
            .await?;
        }
        None => {
            create!(OpdsCredential {
                user: &user,
                username: &input.username,
                password_hash: &plain_secret,
            })
            .await?;
        }
    }

    inertia::flash("opdsSecret", plain_secret)?;
    inertia::flash(
        "toast",
        "Credencial OPDS salva. Copie a senha exibida abaixo — ela não será mostrada novamente.",
    )?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    if let Some(credential) =
        OpdsCredential::first_where(OpdsCredential::user_id.eq(user.id)).await?
    {
        credential.delete().await?;
        inertia::flash("toast", "Credencial OPDS revogada.")?;
    }

    Ok(Redirect::back())
}

fn suggest_username(user: &User) -> String {
    let local_part = user.email.split('@').next().unwrap_or("reader");
    let cleaned: String = local_part
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .take(48)
        .collect();

    if cleaned.len() >= 3 && cleaned.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        cleaned
    } else {
        format!("reader-{}", user.id)
    }
}
