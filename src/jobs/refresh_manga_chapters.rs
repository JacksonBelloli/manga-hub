use laravel::prelude::*;
use laravel::queue::{Queueable, job};

use crate::services::catalog::CatalogProvider;
use crate::services::releases::DiscoveryService;

#[derive(Debug, Clone, Queueable)]
pub struct RefreshMangaChaptersJob {
    pub manga_id: u64,
}

#[job(queue = "updates", tries = 1, timeout = 3.minutes())]
impl RefreshMangaChaptersJob {
    pub async fn handle(self, provider: Inject<dyn CatalogProvider>) -> laravel::Result<()> {
        DiscoveryService::refresh_manga(self.manga_id, &*provider).await?;
        Ok(())
    }
}
