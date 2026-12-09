use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct SuwayomiConfig {
    #[env("SUWAYOMI_URL", default = "http://127.0.0.1:4567")]
    pub url: String,

    #[env("SUWAYOMI_TIMEOUT", seconds, default = 15)]
    pub timeout: ExactDuration,

    #[env("SUWAYOMI_CONNECT_TIMEOUT", seconds, default = 5)]
    pub connect_timeout: ExactDuration,

    #[env("SUWAYOMI_AUTH_USER")]
    pub auth_user: Option<String>,

    #[env("SUWAYOMI_AUTH_PASSWORD")]
    pub auth_password: Option<String>,
}

impl SuwayomiConfig {
    pub fn base_url(&self) -> &str {
        self.url.trim_end_matches('/')
    }

    pub fn basic_auth(&self) -> Option<(&str, &str)> {
        let user = self.auth_user.as_deref().map(str::trim).filter(|v| !v.is_empty())?;
        let password = self.auth_password.as_deref().unwrap_or_default();

        Some((user, password))
    }
}
