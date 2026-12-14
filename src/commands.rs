//! `hibira-chat:*` console commands.

use std::time::Duration;

use hibira::localchat::WorkerOptions;
use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::{BroadcastPublisher, Chat};

fn fail(e: hibira::localchat::Error) -> laravel::Error {
    laravel::abort_with(500, e.to_string())
}

/// Show the chat outbox counts (pending, dead, published).
#[command("hibira-chat:outbox")]
pub async fn outbox(console: &mut Console, chat: Inject<Chat>) -> laravel::Result<()> {
    let st = chat.outbox_stats().await.map_err(fail)?;
    console.line(format!(
        "pending {}, dead {}, published {}",
        st.pending, st.dead, st.published
    ));
    Ok(())
}

/// Make dead outbox rows pending again.
#[command("hibira-chat:retry")]
pub async fn retry(console: &mut Console, chat: Inject<Chat>) -> laravel::Result<()> {
    let n = chat.retry_outbox().await.map_err(fail)?;
    console.success(format!("{n} rows will be published again."));
    Ok(())
}

/// Delete outbox rows published more than --hours ago.
#[command("hibira-chat:prune")]
pub async fn prune(
    /// Keep rows published within this many hours.
    #[arg(long, default_value_t = 24)]
    hours: u64,
    console: &mut Console,
    chat: Inject<Chat>,
) -> laravel::Result<()> {
    let n = chat
        .prune_outbox(Some(Duration::from_secs(hours * 3600)))
        .await
        .map_err(fail)?;
    console.success(format!("{n} published rows deleted."));
    Ok(())
}

/// Publish the chat outbox until stopped (for HIBIRA_CHAT_OUTBOX=off).
#[command("hibira-chat:work", long_running)]
pub async fn work(chat: Inject<Chat>) -> laravel::Result<()> {
    let opts = WorkerOptions::default();
    loop {
        match chat.publish_outbox(&opts, &BroadcastPublisher).await {
            Ok(n) if n > 0 => continue,
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "hibira chat: outbox pass failed"),
        }
        tokio::time::sleep(opts.interval).await;
    }
}
