use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("chapters", |table| {
            table.id();
            table
                .foreign_id("manga_id")
                .references("mangas")
                .cascade_on_delete();
            table.string("external_id").length(500);
            table.string("remote_id").length(128).nullable();
            table.string("name").length(500);
            table.double("chapter_number").nullable();
            table.string("scanlator").nullable();
            table.big_integer("source_order").default(0);
            table.integer("page_count").nullable();
            table.timestamp("uploaded_at").nullable();
            table.timestamps();

            table.unique(["manga_id", "external_id"]);
            table.index(["manga_id", "source_order"]);
            table.index(["manga_id", "remote_id"]);
        })
        .await
}
