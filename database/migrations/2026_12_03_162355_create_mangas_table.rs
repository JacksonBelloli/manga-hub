use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mangas", |table| {
            table.id();
            table.foreign_id("source_id").constrained().restrict_on_delete();
            table.string("external_id").length(500);
            table.string("remote_id").length(128).nullable();
            table.string("title").length(500);
            table.string("author").nullable();
            table.string("artist").nullable();
            table.text("description").nullable();
            table.string("status").length(32).default("unknown");
            table.jsonb("genres").default("[]");
            table.text("cover_url").nullable();
            table.text("source_url").nullable();
            table.timestamp("metadata_synced_at").nullable();
            table.timestamps();

            table.unique(["source_id", "external_id"]);
            table.index(["source_id", "remote_id"]);
        })
        .await
}
