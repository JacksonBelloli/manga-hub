use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Chapter, LibraryEntry, MangaUpdateState, Source};
use crate::services::catalog::RemoteMangaStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MangaStatus {
    Ongoing,
    Completed,
    Hiatus,
    Cancelled,
    Licensed,
    PublishingFinished,
    #[default]
    Unknown,
}

impl From<RemoteMangaStatus> for MangaStatus {
    fn from(status: RemoteMangaStatus) -> Self {
        match status {
            RemoteMangaStatus::Ongoing => Self::Ongoing,
            RemoteMangaStatus::Completed => Self::Completed,
            RemoteMangaStatus::Hiatus => Self::Hiatus,
            RemoteMangaStatus::Cancelled => Self::Cancelled,
            RemoteMangaStatus::Licensed => Self::Licensed,
            RemoteMangaStatus::PublishingFinished => Self::PublishingFinished,
            RemoteMangaStatus::Unknown => Self::Unknown,
        }
    }
}

#[model(table = "mangas")]
pub struct Manga {
    pub id: u64,
    pub source_id: u64,
    pub external_id: String,
    pub remote_id: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub artist: Option<String>,
    pub description: Option<String>,
    #[default]
    pub status: MangaStatus,
    #[default]
    pub genres: Json<Vec<String>>,
    pub cover_url: Option<String>,
    pub source_url: Option<String>,
    pub metadata_synced_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub source: BelongsTo<Source>,
    #[has_many]
    pub chapters: HasMany<Chapter>,
    #[has_many]
    pub library_entries: HasMany<LibraryEntry>,
    #[has_one]
    pub update_state: HasOne<Option<MangaUpdateState>>,
}

#[factory(Manga)]
pub struct MangaFactory;

impl MangaFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Manga> {
        let external_num = fake.unique().number(1_000..999_999);

        create!(Manga {
            source: Source::factory(),
            external_id: format!("/manga/{external_num}"),
            remote_id: external_num.to_string(),
            title: fake.sentence(),
            author: fake.name(),
            status: MangaStatus::Ongoing,
            genres: Json(vec!["Action".to_owned(), "Adventure".to_owned()]),
        })
    }

    pub fn status(self, status: MangaStatus) -> Self {
        self.state(move |manga, _| manga.status(status))
    }
}
