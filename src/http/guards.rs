use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::hash;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};

use crate::models::{OpdsCredential, User};

const LAST_USED_TOUCH_MINUTES: i64 = 5;

#[singleton]
pub struct OpdsBasicAuth;

impl RequestGuard for OpdsBasicAuth {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some((raw_username, password)) = parse_basic_authorization(request.header("authorization"))
        else {
            return Ok(None);
        };

        let username = raw_username.trim().to_ascii_lowercase();
        if username.is_empty() || password.is_empty() {
            return Ok(None);
        }

        let limit = Limit::per_minute(10);
        let key = format!("opds-auth:{username}|{}", request.ip());
        rate_limit::check(&key, limit).await??;

        let Some(credential) = OpdsCredential::query()
            .with(OpdsCredential::user)
            .filter(OpdsCredential::username.eq(&username))
            .first()
            .await?
        else {
            rate_limit::hit(&key, limit).await?;
            tracing::warn!(opds.username = %username, ip = %request.ip(), "OPDS auth failed: unknown username");
            return Ok(None);
        };

        if !hash::check(&password, &credential.password_hash).await {
            rate_limit::hit(&key, limit).await?;
            tracing::warn!(opds.username = %username, ip = %request.ip(), "OPDS auth failed: invalid secret");
            return Ok(None);
        }

        rate_limit::clear(&key).await?;

        let now = laravel::now();
        let should_touch = match credential.last_used_at {
            None => true,
            Some(last_used) => last_used < (&now - LAST_USED_TOUCH_MINUTES.minutes()).timestamp(),
        };

        if should_touch {
            let _ = OpdsCredential::query()
                .filter(OpdsCredential::id.eq(credential.id))
                .update_values(laravel::db::values! { last_used_at: Some(&now) })
                .await;
        }

        let user = User::find(credential.user_id).await?;
        Ok(user)
    }
}

fn parse_basic_authorization(header_value: Option<&str>) -> Option<(String, String)> {
    let raw = header_value?.trim();
    let (scheme, encoded) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }

    let decoded = STANDARD.decode(encoded.trim()).ok()?;
    let decoded_str = String::from_utf8(decoded).ok()?;
    let (username, password) = decoded_str.split_once(':')?;

    Some((username.to_owned(), password.to_owned()))
}
