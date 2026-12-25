use std::path::PathBuf;

use laravel::cache;
use laravel::http::{File, Streamed, header};
use laravel::model::{create, update};
use laravel::prelude::*;
use tokio::io::AsyncReadExt;

use crate::models::UserChapterDownload;
use crate::services::opds::CBZ_MIME;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const RANGE_DEDUP_WINDOW_SECONDS: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeDeliveryKind {
    Full,
    PartialWithoutEof,
    PartialCoveringEof,
}

pub fn classify_range_header(range_header: Option<&str>, file_size: u64) -> RangeDeliveryKind {
    let Some(raw) = range_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return RangeDeliveryKind::Full;
    };

    let Some(spec) = raw.strip_prefix("bytes=") else {
        return RangeDeliveryKind::PartialWithoutEof;
    };

    let first_range = spec.split(',').next().unwrap_or("").trim();
    let Some((start_str, end_str)) = first_range.split_once('-') else {
        return RangeDeliveryKind::PartialWithoutEof;
    };

    if start_str.is_empty() {
        // Suffix range: bytes=-N
        return match end_str.trim().parse::<u64>() {
            Ok(suffix) if suffix > 0 => RangeDeliveryKind::PartialCoveringEof,
            _ => RangeDeliveryKind::PartialWithoutEof,
        };
    }

    let Ok(start) = start_str.trim().parse::<u64>() else {
        return RangeDeliveryKind::PartialWithoutEof;
    };

    if file_size == 0 || start >= file_size {
        return RangeDeliveryKind::PartialWithoutEof;
    }

    if end_str.trim().is_empty() {
        return RangeDeliveryKind::PartialCoveringEof;
    }

    match end_str.trim().parse::<u64>() {
        Ok(end) if end >= file_size.saturating_sub(1) => RangeDeliveryKind::PartialCoveringEof,
        _ => RangeDeliveryKind::PartialWithoutEof,
    }
}

pub struct AcquisitionHistory;

impl AcquisitionHistory {
    pub async fn record_delivery(
        user_id: u64,
        chapter_id: u64,
        is_range: bool,
    ) -> laravel::Result<UserChapterDownload> {
        let lock_key = format!("acq:record:{user_id}:{chapter_id}");
        cache::lock(&lock_key, 15.seconds())?
            .block(5.seconds())
            .get(async || {
                let now = laravel::now();
                let existing = UserChapterDownload::first_where(
                    UserChapterDownload::user_id.eq(user_id)
                        & UserChapterDownload::chapter_id.eq(chapter_id),
                )
                .await?;

                match existing {
                    Some(mut record) => {
                        let within_range_window = is_range
                            && record.last_downloaded_at
                                >= (&now - RANGE_DEDUP_WINDOW_SECONDS.seconds()).timestamp();

                        let next_count = if within_range_window {
                            record.download_count
                        } else {
                            record.download_count.saturating_add(1)
                        };

                        update!(record {
                            last_downloaded_at: now.clone(),
                            download_count: next_count,
                            restored_to_releases_at: None::<laravel::time::Timestamp>,
                        })
                        .await?;

                        Ok(record)
                    }
                    None => {
                        create!(UserChapterDownload {
                            user_id,
                            chapter_id,
                            first_downloaded_at: now.clone(),
                            last_downloaded_at: now,
                            download_count: 1,
                        })
                        .await
                    }
                }
            })
            .await
    }

    pub async fn restore_to_releases(user_id: u64, chapter_id: u64) -> laravel::Result<bool> {
        let Some(mut record) = UserChapterDownload::first_where(
            UserChapterDownload::user_id.eq(user_id) & UserChapterDownload::chapter_id.eq(chapter_id),
        )
        .await?
        else {
            return Ok(false);
        };

        let now = laravel::now();
        update!(record {
            restored_to_releases_at: Some(now),
        })
        .await?;

        Ok(true)
    }
}

pub async fn stream_cbz_with_tracking(
    full_path: PathBuf,
    download_name: String,
    range_header: Option<String>,
    user_id: u64,
    chapter_id: u64,
) -> laravel::Result<Response> {
    let file_size = tokio::fs::metadata(&full_path).await?.len();

    if range_header.is_some() {
        if classify_range_header(range_header.as_deref(), file_size)
            == RangeDeliveryKind::PartialCoveringEof
            && let Err(error) = AcquisitionHistory::record_delivery(user_id, chapter_id, true).await
        {
            laravel::report(error);
        }

        return Ok(File::download(full_path)
            .name(download_name)
            .content_type(CBZ_MIME)
            .into_response());
    }

    let safe_filename = download_name.replace('"', "");
    let content_disposition = format!("attachment; filename=\"{safe_filename}\"");

    let streamed = Streamed::channel(async move |sender| {
        let mut file = tokio::fs::File::open(&full_path).await?;
        let mut buffer = vec![0u8; STREAM_CHUNK_BYTES];

        loop {
            let bytes_read = file.read(&mut buffer).await?;
            if bytes_read == 0 {
                break;
            }
            sender.send(buffer[..bytes_read].to_vec()).await?;
        }

        // Only reached when all bytes were sent without client disconnect.
        if let Err(error) = AcquisitionHistory::record_delivery(user_id, chapter_id, false).await {
            laravel::report(error);
        }

        Ok(())
    })
    .content_type(CBZ_MIME)
    .with_headers([
        ("content-length", file_size.to_string()),
        ("content-disposition", content_disposition),
        ("accept-ranges", "bytes".to_owned()),
        ("cache-control", "private, no-store".to_owned()),
        (header::X_CONTENT_TYPE_OPTIONS.as_str(), "nosniff".to_owned()),
    ]);

    Ok(streamed.into_response())
}
