use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct ReleasesConfig {
    #[env("MANGAHUB_RELEASES_ENABLED", default = true)]
    pub enabled: bool,

    #[env("MANGAHUB_RELEASES_CHECK_INTERVAL_MINUTES", default = 60)]
    pub check_interval_minutes: u64,

    #[env("MANGAHUB_RELEASES_UPDATE_CONCURRENCY", default = 1)]
    pub update_concurrency: usize,

    #[env("MANGAHUB_RELEASES_MAX_STAGGER_SECONDS", default = 180)]
    pub max_stagger_seconds: u64,
}

impl ReleasesConfig {
    pub fn effective_interval_minutes(&self) -> u64 {
        self.check_interval_minutes.clamp(5, 1440)
    }

    pub fn effective_concurrency(&self) -> usize {
        self.update_concurrency.clamp(1, 4)
    }

    pub fn effective_max_stagger_seconds(&self) -> u64 {
        self.max_stagger_seconds.min(600)
    }
}
