use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Manga;

#[model]
pub struct MangaUpdateState {
    pub id: u64,
    pub manga_id: u64,
    pub last_checked_at: Option<Timestamp>,
    pub last_successful_check_at: Option<Timestamp>,
    pub next_check_at: Option<Timestamp>,
    #[default]
    pub consecutive_failures: i32,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub manga: BelongsTo<Manga>,
}

#[factory(MangaUpdateState)]
pub struct MangaUpdateStateFactory;

impl MangaUpdateStateFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<MangaUpdateState> {
        create!(MangaUpdateState {
            manga: Manga::factory(),
            consecutive_failures: 0,
        })
    }
}
