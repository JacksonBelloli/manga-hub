use laravel::inertia;
use laravel::prelude::*;

use crate::models::{ChapterDownload, ChapterDownloadPolicy, User};
use crate::services::downloads::DownloadManager;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    chapter_download: ChapterDownload,
) -> laravel::Result<Redirect> {
    user.authorize(ChapterDownloadPolicy::manage, &chapter_download)
        .await?;

    DownloadManager::retry(&user, chapter_download).await?;
    inertia::flash("toast", "Download recolocado na fila.")?;

    Ok(Redirect::back())
}
