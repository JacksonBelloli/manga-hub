use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct DownloadConfig {
    #[env("MANGAHUB_STORAGE_PATH", default = "storage/app/mangas")]
    pub storage_path: String,

    #[env("MANGAHUB_MAX_STORAGE_MB", default = 4096)]
    pub max_storage_mb: u64,

    #[env("MANGAHUB_DOWNLOAD_CONCURRENCY", default = 2)]
    pub page_concurrency: usize,

    #[env("MANGAHUB_DOWNLOAD_PAGE_TIMEOUT", seconds, default = 30)]
    pub page_timeout: ExactDuration,

    #[env("MANGAHUB_DOWNLOAD_MAX_RETRIES", default = 3)]
    pub max_retries: u32,

    #[env("MANGAHUB_DOWNLOAD_STALE_MINUTES", default = 15)]
    pub stale_minutes: u64,

    #[env("MANGAHUB_OPDS_PAGE_SIZE", default = 30)]
    pub opds_page_size: usize,

    #[env("MANGAHUB_OPDS_CHAPTERS_CACHE_MINUTES", default = 10)]
    pub opds_chapters_cache_minutes: i64,

    #[env("MANGAHUB_OPDS_ON_DEMAND_WAIT_SECONDS", default = 12)]
    pub opds_on_demand_wait_seconds: u64,
}

impl DownloadConfig {
    pub fn max_storage_bytes(&self) -> u64 {
        self.max_storage_mb.saturating_mul(1024 * 1024)
    }

    pub fn effective_page_concurrency(&self) -> usize {
        self.page_concurrency.clamp(1, 6)
    }

    pub fn effective_opds_page_size(&self) -> usize {
        self.opds_page_size.clamp(5, 100)
    }

    pub fn effective_opds_chapters_cache_minutes(&self) -> i64 {
        self.opds_chapters_cache_minutes.clamp(1, 120)
    }

    /// Bounded below KOReader's 15s `FILE_BLOCK_TIMEOUT` so slow generations never stall the client.
    pub fn effective_opds_wait_seconds(&self) -> u64 {
        self.opds_on_demand_wait_seconds.min(14)
    }
}
