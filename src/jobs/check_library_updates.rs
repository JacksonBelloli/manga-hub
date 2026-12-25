use laravel::queue::{Queueable, job};

use crate::services::releases::DiscoveryService;

#[derive(Debug, Clone, Default, Queueable)]
pub struct CheckLibraryUpdatesJob;

#[job(queue = "updates", tries = 1, timeout = 2.minutes())]
impl CheckLibraryUpdatesJob {
    pub async fn handle(self) -> laravel::Result<()> {
        let summary = DiscoveryService::dispatch_due_updates().await?;

        tracing::info!(
            eligible = summary.eligible_mangas,
            enqueued = summary.enqueued,
            skipped = summary.skipped_already_queued,
            "Checked library mangas for release updates"
        );

        Ok(())
    }
}
