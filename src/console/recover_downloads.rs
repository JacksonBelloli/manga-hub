use laravel::console::{Console, command};

use crate::services::downloads::DownloadManager;

/// Recover interrupted chapter downloads and clean up orphaned temporary files...
#[command("downloads:recover")]
async fn recover_downloads(console: &mut Console) -> laravel::Result<()> {
    let summary = DownloadManager::recover_stale_downloads().await?;

    console.line(format!(
        "Recovered {} stale download(s) and cleaned {} orphaned temp directory(ies).",
        summary.recovered_downloads, summary.cleaned_temp_dirs
    ));

    Ok(())
}
