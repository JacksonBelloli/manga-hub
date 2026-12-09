use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("chapter_downloads", |table| {
            table.id();
            table
                .foreign_id("requested_by_user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("chapter_id")
                .constrained()
                .cascade_on_delete();
            table.string("status").length(32).default("pending");
            table.integer("total_pages").default(0);
            table.integer("downloaded_pages").default(0);
            table.text("storage_path").nullable();
            table.big_integer("file_size_bytes").nullable();
            table.integer("attempts").default(0);
            table.text("error_message").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("completed_at").nullable();
            table.timestamps();

            table.unique(["chapter_id"]);
            table.index(["status", "created_at"]);
            table.index(["status", "updated_at"]);
        })
        .await
}
