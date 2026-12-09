use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Manga;

#[model]
pub struct Source {
    pub id: u64,
    #[default]
    pub provider: String,
    pub external_id: String,
    pub name: String,
    #[default]
    pub lang: String,
    #[default]
    pub is_enabled: bool,
    #[default]
    pub is_nsfw: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub mangas: HasMany<Manga>,
}

#[factory(Source)]
pub struct SourceFactory;

impl SourceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Source> {
        create!(Source {
            external_id: format!("src-{}", fake.unique().number(1_000..999_999)),
            name: fake.company(),
        })
    }

    pub fn provider(self, provider: impl Into<String>) -> Self {
        let provider = provider.into();
        self.state(move |source, _| source.provider(&provider))
    }

    pub fn disabled(self) -> Self {
        self.state(|source, _| source.is_enabled(false))
    }

    pub fn nsfw(self) -> Self {
        self.state(|source, _| source.is_nsfw(true))
    }
}
