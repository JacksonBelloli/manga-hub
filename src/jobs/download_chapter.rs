use laravel::prelude::*;
use laravel::queue::{Queueable, job};

use crate::services::catalog::CatalogProvider;
use crate::services::downloads::DownloadManager;

#[derive(Debug, Clone, Queueable)]
pub struct DownloadChapterJob {
    pub download_id: u64,
}

#[job(queue = "downloads", tries = 1, timeout = 15.minutes())]
impl DownloadChapterJob {
    pub async fn handle(self, provider: Inject<dyn CatalogProvider>) -> laravel::Result<()> {
        DownloadManager::process_download(self.download_id, &*provider).await
    }
}
