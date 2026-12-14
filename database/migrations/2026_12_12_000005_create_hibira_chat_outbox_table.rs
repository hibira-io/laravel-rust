//! The outbox: hints written in the same transaction as the change, published after commit.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let p = crate::table_prefix();
    tx.schema()
        .create(format!("{p}outbox"), |t| {
            t.id();
            t.string("channel").length(200);
            t.string("event").length(100);
            t.json("payload");
            t.integer("attempts").default(0);
            t.timestamp("available_at").precision(6);
            t.timestamp("claimed_until").precision(6).nullable();
            t.timestamp("published_at").precision(6).nullable();
            t.timestamp("dead_at").precision(6).nullable();
            t.string("last_error").length(500).nullable();
            t.timestamp("created_at").precision(6);
            t.index(["published_at", "dead_at", "available_at"]);
        })
        .await
}
