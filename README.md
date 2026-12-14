# hibira-laravel-rust (Preview)

[Hibira](https://hibira.io) for [Laravel Rust](https://laravel.com/rust):
**chat stored in your own database**, with Hibira carrying only realtime hints.

- Conversations, members, messages and reactions live in your app's database,
  created by this package's migrations and read through your app's own
  connection (SQLite, PostgreSQL, MySQL / MariaDB).
- Every change is written in one transaction together with an outbox row. A
  tick then publishes a hint such as `{"seq":12,"from":"7","rev":31}` to
  `private-chat.{conversation}` / `private-chat-user.{user}` through your
  `reverb` broadcast connection pointed at Hibira. **Message text never goes
  through Hibira**; clients load it from your API.
- There is never a fallback to Hibira's hosted Chat API. `HIBIRA_CHAT_DRIVER`
  must be `local`, or the app does not start.
- The routes follow the shared chat spec 1.1, so `@hibira-io/chat-ui` and the
  iOS / Android / Flutter / React Native UI kits work unchanged. The package
  passes the spec's conformance suite (17/17) on SQLite, PostgreSQL and
  MariaDB.

> Preview: Laravel Rust itself is in beta. This package pins
> `laravel-rust = "=0.3.0"`; expect a new Preview release for each Laravel
> Rust minor version.

## Install

```toml
[dependencies]
hibira-laravel-rust = { version = "=0.1.0-preview.1", features = ["postgres"] } # or sqlite, mysql
laravel-rust = { version = "=0.3.0", features = ["reverb", "database-postgres"] }
```

```rust
// src/app.rs
Application::configure()
    .with_providers(|providers| {
        providers.add(hibira_laravel::HibiraChat::for_user::<User>());
    })
    .with_routing(|routing, _| {
        routing.channels(|channels| {
            hibira_laravel::channels(channels); // chat.{conversation}, chat-user.{user}
            routes::channels::routes(channels);
        });
    })
```

```sh
laravel migrate   # creates chat_conversations, chat_conversation_members, chat_messages, chat_reactions, chat_outbox
```

Point the `reverb` broadcast connection at your Hibira app (values from the
app page in the Hibira console):

```sh
BROADCAST_CONNECTION=reverb
REVERB_APP_ID=...
REVERB_APP_KEY=...
REVERB_APP_SECRET=...    # server only
REVERB_HOST=ws.hibira.io
REVERB_PORT=443
REVERB_SCHEME=https
```

Echo / pusher-js in the browser use the same key and host, and authorize at
`/broadcasting/auth` as usual.

## Settings

| Variable | Default | |
| --- | --- | --- |
| `HIBIRA_CHAT_DRIVER` | `local` | anything else refuses to start |
| `HIBIRA_CHAT_PATH` | `/api/chat` | where the routes are served |
| `HIBIRA_CHAT_API_GROUP` | `false` | serve in the `api` group (bearer tokens, no session/CSRF); the path is then relative to the API prefix |
| `HIBIRA_CHAT_TABLE_PREFIX` | `chat_` | |
| `HIBIRA_CHAT_OUTBOX` | `all` | which processes publish: `all`, `server`, `worker`, `off` (then run `hibira-chat:work`) |
| `HIBIRA_CHAT_MAX_TEXT` | `4000` | characters |
| `HIBIRA_CHAT_SENDS_PER_MINUTE` / `HIBIRA_CHAT_READS_PER_MINUTE` | `30` / `120` | per user, `-1` turns off |

Hooks on the provider: `.names(..)` (display names), `.authorize(..)`
(policy: deny any action with 403), `.removed(..)` (after a member is
removed, for example to terminate their connections), `.tenancy()` with
`HibiraChat::with_identity(..)` returning the tenant. Non-members always get
404, removed members lose API and channel access at once, and sends are
idempotent by `client_id`.

Commands: `hibira-chat:outbox` (pending / dead / published counts),
`hibira-chat:retry`, `hibira-chat:prune --hours 24`, `hibira-chat:work`.

`Inject<hibira_laravel::Chat>` gives you the engine (`send`, `sync`, `create`,
...) for server-side use; its writes join your open `db::transaction`.

## Compatibility

| | Tested |
| --- | --- |
| Laravel Rust | 0.3.0 (pinned) |
| Rust | 1.99 |
| Databases | SQLite 3, PostgreSQL 16, MySQL 8.4 / MariaDB 10.11 |
| Chat spec | 1.1, conformance 17/17 |
| Engine | `hibira` 0.3 crate `localchat` (shared with the Axum / Actix integration) |

## 中文摘要

Laravel Rust 的 Hibira 聊天套件（Preview）：對話、成員、訊息與表情回應存在你自己的資料庫（SQLite / PostgreSQL / MySQL），由本套件的 migration 建表、走 app 自己的連線。每個變更與 outbox 在同一個 transaction 寫入，再由 tick 透過指向 Hibira 的 `reverb` broadcast 連線送出不含訊息內容的通知（seq / rev / from），訊息內容只從你的 API 讀取。`HIBIRA_CHAT_DRIVER` 必須是 `local`，絕不會自動改用 Hibira 託管的 Chat API。路由符合共用規格 1.1，可直接搭配 `@hibira-io/chat-ui` 與各平台 UI kit，三種資料庫皆通過 17/17 相容測試。Laravel Rust 仍是 beta，本套件鎖定 `laravel-rust = "=0.3.0"`。
