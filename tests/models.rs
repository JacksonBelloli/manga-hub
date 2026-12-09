use app::models::{
    LibraryEntry, LibraryEntryPolicy, Manga, MangaStatus, Source, TrackingStatus, User,
};
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn source_persists_defaults_and_enforces_provider_external_id_uniqueness(
    _app: Application,
) -> laravel::Result<()> {
    let source = create!(Source {
        external_id: "2499283573021220255",
        name: "MangaDex",
    })
    .await?;

    assert_eq!(source.provider, "suwayomi");
    assert_eq!(source.lang, "all");
    assert!(source.is_enabled);
    assert!(!source.is_nsfw);

    let duplicate = create!(Source {
        external_id: "2499283573021220255",
        name: "MangaDex Duplicate",
    })
    .await;
    assert!(duplicate.is_err());

    let other_provider = create!(Source {
        provider: "local",
        external_id: "2499283573021220255",
        name: "Local Catalog",
    })
    .await?;
    assert_eq!(other_provider.provider, "local");

    Ok(())
}

#[laravel::test]
async fn manga_persists_metadata_and_enforces_source_external_id_uniqueness(
    _app: Application,
) -> laravel::Result<()> {
    let source_a = Source::factory().create().await?;
    let source_b = Source::factory().create().await?;

    let manga = create!(Manga {
        source: &source_a,
        external_id: "/manga/one-piece",
        remote_id: "101",
        title: "One Piece",
        author: "Eiichiro Oda",
        status: MangaStatus::Ongoing,
        genres: Json(vec!["Action".to_owned(), "Adventure".to_owned()]),
    })
    .await?;

    assert_eq!(manga.source_id, source_a.id);
    assert_eq!(manga.status, MangaStatus::Ongoing);
    assert_eq!(manga.genres.0, vec!["Action", "Adventure"]);

    let duplicate = create!(Manga {
        source: &source_a,
        external_id: "/manga/one-piece",
        title: "One Piece Duplicate",
    })
    .await;
    assert!(duplicate.is_err());

    let same_external_other_source = create!(Manga {
        source: &source_b,
        external_id: "/manga/one-piece",
        title: "One Piece Mirror",
    })
    .await?;
    assert_eq!(same_external_other_source.source_id, source_b.id);

    Ok(())
}

#[laravel::test]
async fn library_entries_link_users_and_mangas_with_uniqueness_and_eager_loading(
    _app: Application,
) -> laravel::Result<()> {
    let user_a = User::factory().create().await?;
    let user_b = User::factory().create().await?;
    let manga = Manga::factory().create().await?;

    let entry_a = create!(LibraryEntry {
        user: &user_a,
        manga: &manga,
        tracking_status: TrackingStatus::Reading,
    })
    .await?;
    assert_eq!(entry_a.tracking_status, TrackingStatus::Reading);

    let duplicate = create!(LibraryEntry {
        user: &user_a,
        manga: &manga,
    })
    .await;
    assert!(duplicate.is_err());

    let entry_b = create!(LibraryEntry {
        user: &user_b,
        manga: &manga,
    })
    .await?;
    assert_eq!(entry_b.tracking_status, TrackingStatus::PlanToRead);

    let loaded = LibraryEntry::query()
        .with((LibraryEntry::user, LibraryEntry::manga))
        .find_or_fail(entry_a.id)
        .await?;
    assert_eq!(loaded.user.id, user_a.id);
    assert_eq!(loaded.manga.id, manga.id);

    user_a.delete().await?;

    assert!(LibraryEntry::find(entry_a.id).await?.is_none());
    assert!(Manga::find(manga.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn library_entry_policy_allows_owner_and_hides_from_other_users(
    _app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other_user = User::factory().create().await?;
    let entry = LibraryEntry::factory()
        .for_(LibraryEntry::user, &owner)
        .create()
        .await?;

    assert!(owner.can(LibraryEntryPolicy::view, &entry).await?);
    assert!(owner.can(LibraryEntryPolicy::update, &entry).await?);
    assert!(owner.can(LibraryEntryPolicy::delete, &entry).await?);

    assert!(!other_user.can(LibraryEntryPolicy::view, &entry).await?);

    let denied = other_user
        .authorize(LibraryEntryPolicy::delete, &entry)
        .await
        .expect_err("another user must not be allowed to delete an entry");
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);

    Ok(())
}
