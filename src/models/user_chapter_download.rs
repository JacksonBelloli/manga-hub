use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Chapter, User};

#[model]
pub struct UserChapterDownload {
    pub id: u64,
    pub user_id: u64,
    pub chapter_id: u64,
    #[default]
    pub first_downloaded_at: Timestamp,
    #[default]
    pub last_downloaded_at: Timestamp,
    #[default]
    pub download_count: i32,
    pub restored_to_releases_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub chapter: BelongsTo<Chapter>,
}

#[factory(UserChapterDownload)]
pub struct UserChapterDownloadFactory;

impl UserChapterDownloadFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<UserChapterDownload> {
        let now = laravel::now();
        create!(UserChapterDownload {
            user: User::factory(),
            chapter: Chapter::factory(),
            first_downloaded_at: now.clone(),
            last_downloaded_at: now,
            download_count: 1,
        })
    }
}
