use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("library_entries", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("manga_id").references("mangas").cascade_on_delete();
            table.string("tracking_status").length(32).default("plan_to_read");
            table.timestamp("added_at").use_current();
            table.timestamp("last_updated_at").nullable();
            table.timestamps();

            table.unique(["user_id", "manga_id"]);
            table.index(["user_id", "tracking_status", "updated_at"]);
        })
        .await
}
