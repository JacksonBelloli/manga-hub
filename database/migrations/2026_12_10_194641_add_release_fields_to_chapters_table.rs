use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("chapters", |table| {
            table.timestamp("discovered_at").use_current();
            table.boolean("is_available").default(true);
            table.index(["manga_id", "is_available", "source_order"]);
            table.index(["manga_id", "discovered_at"]);
        })
        .await?;

    // Preserve original discovery timestamp for existing chapters added before this migration.
    tx.query("UPDATE chapters SET discovered_at = created_at WHERE discovered_at > created_at")
        .statement()
        .await?;

    Ok(())
}
