//! Conversation members.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let p = crate::table_prefix();
    tx.schema()
        .create(format!("{p}conversation_members"), |t| {
            t.id();
            t.foreign_ulid("conversation_id").references(format!("{p}conversations")).cascade_on_delete();
            t.string("user_id").length(64);
            t.string("role").length(16).default("member");
            t.big_integer("last_read_seq").default(0);
            t.timestamp("muted_until").precision(6).nullable();
            t.timestamp("archived_at").precision(6).nullable();
            t.timestamp("joined_at").precision(6);
            t.timestamp("left_at").precision(6).nullable();
            t.unique(["conversation_id", "user_id"]);
            t.index(["user_id", "left_at"]);
        })
        .await
}
