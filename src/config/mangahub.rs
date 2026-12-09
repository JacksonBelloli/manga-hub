use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct MangaHubConfig {
    #[env("MANGAHUB_ALLOW_REGISTRATION", default = true)]
    pub allow_registration: bool,

    #[env("MANGAHUB_OPDS_REQUIRE_HTTPS", default = false)]
    pub opds_require_https: bool,

    #[env("MANGAHUB_TRUSTED_PROXIES", default = "")]
    pub trusted_proxies: String,
}

impl MangaHubConfig {
    pub fn should_require_opds_https(&self) -> bool {
        laravel::config().app.env.is_production() || self.opds_require_https
    }

    pub fn trusted_proxies_list(&self) -> Vec<String> {
        self.trusted_proxies
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
