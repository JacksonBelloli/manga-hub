use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("manga_update_states", |table| {
            table.id();
            table
                .foreign_id("manga_id")
                .unique()
                .references("mangas")
                .cascade_on_delete();
            table.timestamp("last_checked_at").nullable();
            table.timestamp("last_successful_check_at").nullable();
            table.timestamp("next_check_at").nullable();
            table.integer("consecutive_failures").default(0);
            table.text("last_error").nullable();
            table.timestamps();

            table.index(["next_check_at"]);
            table.index(["consecutive_failures"]);
        })
        .await
}
