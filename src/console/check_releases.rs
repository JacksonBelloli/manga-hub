use laravel::console::{Console, command};

use crate::services::releases::DiscoveryService;

/// Check tracked library mangas and enqueue chapter discovery jobs for due mangas.
#[command("releases:check")]
async fn check_releases(console: &mut Console) -> laravel::Result<()> {
    let summary = DiscoveryService::dispatch_due_updates().await?;

    console.line(format!(
        "Eligible mangas: {}, enqueued: {}, skipped (already queued): {}.",
        summary.eligible_mangas, summary.enqueued, summary.skipped_already_queued
    ));

    Ok(())
}
