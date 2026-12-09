use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Chapter, LibraryEntry, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    #[default]
    Pending,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Pending | Self::Downloading)
    }

    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Failed | Self::Cancelled)
    }
}

#[model]
pub struct ChapterDownload {
    pub id: u64,
    pub requested_by_user_id: Option<u64>,
    pub chapter_id: u64,
    #[default]
    pub status: DownloadStatus,
    #[default]
    pub total_pages: i32,
    #[default]
    pub downloaded_pages: i32,
    pub storage_path: Option<String>,
    pub file_size_bytes: Option<i64>,
    #[default]
    pub attempts: i32,
    pub error_message: Option<String>,
    pub started_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "requested_by_user_id")]
    pub requested_by: BelongsTo<Option<User>>,
    #[belongs_to]
    pub chapter: BelongsTo<Chapter>,
}

pub struct ChapterDownloadPolicy;

#[policy]
impl ChapterDownloadPolicy {
    pub async fn access(user: &User, download: &ChapterDownload) -> laravel::Result<Access> {
        Self::allow_authorized_reader(user, download).await
    }

    pub async fn manage(user: &User, download: &ChapterDownload) -> laravel::Result<Access> {
        Self::allow_authorized_reader(user, download).await
    }
}

impl ChapterDownloadPolicy {
    /// Artifacts are shared per chapter across all users who have the manga in their library
    /// (or the user who originally requested the download).
    async fn allow_authorized_reader(
        user: &User,
        download: &ChapterDownload,
    ) -> laravel::Result<Access> {
        if download.requested_by_user_id == Some(user.id) {
            return Ok(Access::allow());
        }

        let Some(chapter) = Chapter::find(download.chapter_id).await? else {
            return Ok(Access::deny_as_not_found());
        };

        let in_library = LibraryEntry::query()
            .filter(
                LibraryEntry::user_id.eq(user.id) & LibraryEntry::manga_id.eq(chapter.manga_id),
            )
            .exists()
            .await?;

        if in_library {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[factory(ChapterDownload)]
pub struct ChapterDownloadFactory;

impl ChapterDownloadFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<ChapterDownload> {
        create!(ChapterDownload {
            chapter: Chapter::factory(),
            status: DownloadStatus::Pending,
            total_pages: 0,
            downloaded_pages: 0,
        })
    }

    pub fn status(self, status: DownloadStatus) -> Self {
        self.state(move |download, _| download.status(status))
    }

    pub fn completed(self, path: impl Into<String>, size_bytes: i64, pages: i32) -> Self {
        let path = path.into();
        self.state(move |download, _| {
            download
                .status(DownloadStatus::Completed)
                .storage_path(Some(path.clone()))
                .file_size_bytes(Some(size_bytes))
                .total_pages(pages)
                .downloaded_pages(pages)
                .completed_at(Some(laravel::now()))
        })
    }
}
