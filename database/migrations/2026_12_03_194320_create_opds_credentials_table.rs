use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("opds_credentials", |table| {
            table.id();
            table
                .foreign_id("user_id")
                .unique()
                .constrained()
                .cascade_on_delete();
            table.string("username").unique();
            table.string("password_hash");
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
