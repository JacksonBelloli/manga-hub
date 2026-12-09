use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct OpdsCredential {
    pub id: u64,
    pub user_id: u64,
    pub username: String,
    #[serde(skip)]
    pub password_hash: PasswordHash,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(OpdsCredential)]
pub struct OpdsCredentialFactory;

impl OpdsCredentialFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OpdsCredential> {
        let suffix = fake.unique().number(1_000..999_999);

        create!(OpdsCredential {
            user: User::factory(),
            username: format!("reader-{suffix}"),
            password_hash: "opds-secret-token",
        })
    }
}
