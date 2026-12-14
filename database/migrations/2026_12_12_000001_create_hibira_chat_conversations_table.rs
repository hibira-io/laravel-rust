//! Conversations (spec/schema.md). The table prefix is HIBIRA_CHAT_TABLE_PREFIX.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let p = crate::table_prefix();
    tx.schema()
        .create(format!("{p}conversations"), |t| {
            t.ulid("id").primary();
            t.string("tenant_id").length(64).nullable().index();
            t.string("type").length(16);
            t.string("direct_key").length(200).nullable().unique();
            t.string("title").nullable();
            t.string("visibility").length(16).default("private");
            t.json("metadata").nullable();
            t.big_integer("last_seq").default(0);
            t.big_integer("rev").default(0);
            t.timestamp("last_message_at").precision(6).nullable().index();
            t.string("created_by").length(64).nullable();
            t.timestamp("created_at").precision(6);
            t.timestamp("updated_at").precision(6);
        })
        .await
}
