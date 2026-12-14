//! Reactions.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let p = crate::table_prefix();
    tx.schema()
        .create(format!("{p}reactions"), |t| {
            t.id();
            t.foreign_ulid("message_id").references(format!("{p}messages")).cascade_on_delete();
            t.string("user_id").length(64);
            t.string("emoji").length(32);
            t.timestamp("created_at").precision(6);
            t.unique(["message_id", "user_id", "emoji"]);
        })
        .await
}
