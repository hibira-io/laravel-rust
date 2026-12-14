//! Messages: seq is per conversation, rev changes with every edit, delete or reaction.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let p = crate::table_prefix();
    tx.schema()
        .create(format!("{p}messages"), |t| {
            t.ulid("id").primary();
            t.foreign_ulid("conversation_id").references(format!("{p}conversations")).cascade_on_delete();
            t.big_integer("seq");
            t.big_integer("rev");
            t.string("sender_id").length(64).nullable();
            t.string("kind").length(16).default("text");
            t.medium_text("text");
            t.json("metadata").nullable();
            t.big_integer("reply_to_seq").nullable();
            t.json("forwarded_from").nullable();
            t.string("client_id").length(64).nullable();
            t.timestamp("edited_at").precision(6).nullable();
            t.timestamp("deleted_at").precision(6).nullable();
            t.timestamp("created_at").precision(6);
            t.unique(["conversation_id", "seq"]);
            t.unique(["conversation_id", "sender_id", "client_id"]);
            t.index(["conversation_id", "rev"]);
        })
        .await
}
