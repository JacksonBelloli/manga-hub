use laravel::model::{BelongsTo, Faker, HasOne, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{ChapterDownload, Manga};

#[model]
pub struct Chapter {
    pub id: u64,
    pub manga_id: u64,
    pub external_id: String,
    pub remote_id: Option<String>,
    pub name: String,
    pub chapter_number: Option<f64>,
    pub scanlator: Option<String>,
    #[default]
    pub source_order: i64,
    pub page_count: Option<i32>,
    pub uploaded_at: Option<Timestamp>,
    #[default]
    pub discovered_at: Timestamp,
    #[default]
    pub is_available: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub manga: BelongsTo<Manga>,
    #[has_one]
    pub download: HasOne<Option<ChapterDownload>>,
}

#[factory(Chapter)]
pub struct ChapterFactory;

impl ChapterFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Chapter> {
        let number = fake.unique().number(1..10_000);

        create!(Chapter {
            manga: Manga::factory(),
            external_id: format!("/chapter/{number}"),
            remote_id: number.to_string(),
            name: format!("Chapter {number}"),
            chapter_number: number as f64,
            source_order: number as i64,
            page_count: 20,
        })
    }
}
