use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sources", |table| {
            table.id();
            table.string("provider").length(32).default("suwayomi");
            table.string("external_id").length(128);
            table.string("name");
            table.string("lang").length(32).default("all");
            table.boolean("is_enabled").default(true);
            table.boolean("is_nsfw").default(false);
            table.timestamps();

            table.unique(["provider", "external_id"]);
            table.index(["provider", "is_enabled"]);
        })
        .await
}
