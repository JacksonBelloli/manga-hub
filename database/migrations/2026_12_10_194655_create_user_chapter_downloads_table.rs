use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("user_chapter_downloads", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("chapter_id").constrained().cascade_on_delete();
            table.timestamp("first_downloaded_at").use_current();
            table.timestamp("last_downloaded_at").use_current();
            table.integer("download_count").default(1);
            table.timestamp("restored_to_releases_at").nullable();
            table.timestamps();

            table.unique(["user_id", "chapter_id"]);
            table.index(["user_id", "last_downloaded_at"]);
            table.index(["chapter_id"]);
        })
        .await
}
