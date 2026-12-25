use laravel::http::{File, Method};
use laravel::prelude::*;

use crate::http::handlers::opds::build_cbz_download_filename;
use crate::models::{Chapter, ChapterDownload, ChapterDownloadPolicy, User};
use crate::services::downloads::DownloadManager;
use crate::services::opds::CBZ_MIME;
use crate::services::releases::stream_cbz_with_tracking;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    chapter_download: ChapterDownload,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ChapterDownloadPolicy::access, &chapter_download)
        .await?;

    let download = ChapterDownload::query()
        .with(ChapterDownload::chapter.with(Chapter::manga))
        .find(chapter_download.id)
        .await?
        .or_abort(404)?;

    let Some(full_path) = DownloadManager::validate_stored_cbz(&download).await else {
        laravel::abort!(404);
    };

    let download_name = build_cbz_download_filename(
        &download.chapter.manga.title,
        &download.chapter.name,
        download.chapter_id,
    );

    if request.method() == Method::HEAD {
        return Ok(File::download(full_path)
            .name(download_name)
            .content_type(CBZ_MIME)
            .into_response());
    }

    let range_header = request.header("range").map(str::to_owned);
    stream_cbz_with_tracking(
        full_path,
        download_name,
        range_header,
        user.id,
        download.chapter_id,
    )
    .await
}
