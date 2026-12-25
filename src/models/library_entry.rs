use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Chapter, Manga, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TrackingStatus {
    Reading,
    #[default]
    PlanToRead,
    Completed,
    OnHold,
    Dropped,
}

#[model]
pub struct LibraryEntry {
    pub id: u64,
    pub user_id: u64,
    pub manga_id: u64,
    #[default]
    pub tracking_status: TrackingStatus,
    #[default]
    pub added_at: Timestamp,
    pub last_updated_at: Option<Timestamp>,
    #[default]
    pub tracking_enabled: bool,
    pub tracking_baseline_chapter_id: Option<u64>,
    pub tracking_baseline_chapter_number: Option<f64>,
    pub tracking_baseline_source_order: Option<i64>,
    pub tracking_initialized_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub manga: BelongsTo<Manga>,
    #[belongs_to(foreign_key = "tracking_baseline_chapter_id")]
    pub baseline_chapter: BelongsTo<Option<Chapter>>,
}

pub struct LibraryEntryPolicy;

#[policy]
impl LibraryEntryPolicy {
    pub fn view(user: &User, entry: &LibraryEntry) -> Access {
        Self::allow_owner(user, entry)
    }

    pub fn update(user: &User, entry: &LibraryEntry) -> Access {
        Self::allow_owner(user, entry)
    }

    pub fn delete(user: &User, entry: &LibraryEntry) -> Access {
        Self::allow_owner(user, entry)
    }
}

impl LibraryEntryPolicy {
    fn allow_owner(user: &User, entry: &LibraryEntry) -> Access {
        if user.id == entry.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(LibraryEntry)]
pub struct LibraryEntryFactory;

impl LibraryEntryFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<LibraryEntry> {
        create!(LibraryEntry {
            user: User::factory(),
            manga: Manga::factory(),
            added_at: laravel::now(),
        })
    }

    pub fn status(self, status: TrackingStatus) -> Self {
        self.state(move |entry, _| entry.tracking_status(status))
    }
}
