use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("library_entries", |table| {
            table.boolean("tracking_enabled").default(true);
            table
                .foreign_id("tracking_baseline_chapter_id")
                .nullable()
                .references("chapters")
                .null_on_delete();
            table.double("tracking_baseline_chapter_number").nullable();
            table.big_integer("tracking_baseline_source_order").nullable();
            table.timestamp("tracking_initialized_at").nullable();

            table.index(["user_id", "tracking_enabled"]);
            table.index(["manga_id", "tracking_enabled"]);
        })
        .await
}
