//! # Hibira for Laravel Rust (Preview)
//!
//! **Customer-managed chat**: conversations and messages live in your app's
//! own database (its migrations, its connection, its transactions). Hibira
//! only carries realtime hints such as `{"seq":12,"from":"7","rev":31}` on
//! `private-chat.{conversation}` and `private-chat-user.{user}`; message text
//! never goes through Hibira, and there is never a fallback to Hibira's
//! hosted Chat API.
//!
//! Each change is written in one transaction together with an outbox row; a
//! tick publishes the outbox through the app's `reverb` broadcast connection
//! pointed at Hibira (Hibira speaks the Pusher / Reverb protocol). The routes
//! follow the shared chat spec (v1.1) so `@hibira-io/chat-ui` and the mobile
//! UI kits work unchanged.
//!
//! ```rust,ignore
//! Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(hibira_laravel::HibiraChat::for_user::<User>());
//!     })
//!     .with_routing(|routing, _| {
//!         routing.channels(|channels| {
//!             hibira_laravel::channels(channels);
//!             // your own channels
//!         });
//!     })
//! ```

mod commands;
mod store;

use std::sync::Arc;
use std::time::Duration;

use hibira::localchat::{
    self, AuthorizeFn, BoxFuture, Config, NamesFn, PublishError, Publisher, RemovedFn, Scope,
    Service, User, WorkerOptions,
};
use laravel::auth::Authenticatable;
use laravel::broadcast::{self, Channels};
use laravel::config::{Config as AppConfig, Env, Section};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::{Host, ServiceProvider};
use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::routing::Params;

pub use hibira::localchat::{Action, Error as ChatError, SPEC_VERSION};
pub use store::{LaravelConn, LaravelStore, LaravelTx};

laravel::db::migrations!(fn migrations = "database/migrations");

/// The package's settings, from the environment.
#[derive(Debug, Clone, Section)]
pub struct ChatConfig {
    /// Must be `local`: this package stores chat in your database. For
    /// Hibira-hosted chat use the Chat API client of the `hibira` crate.
    #[env("HIBIRA_CHAT_DRIVER", default = "local")]
    pub driver: String,
    /// Where the routes are served. With `api_group`, it is relative to the
    /// app's API prefix (`/api/chat` becomes `/chat` under `/api`).
    #[env("HIBIRA_CHAT_PATH", default = "/api/chat")]
    pub path: String,
    /// Serve the routes in the `api` group (bearer tokens, no session or
    /// CSRF) instead of `web`.
    #[env("HIBIRA_CHAT_API_GROUP", default = false)]
    pub api_group: bool,
    #[env("HIBIRA_CHAT_TABLE_PREFIX", default = "chat_")]
    pub table_prefix: String,
    /// Which processes publish the outbox: `all` (server and queue
    /// workers), `server`, `worker`, or `off` (run `hibira-chat:work`).
    #[env("HIBIRA_CHAT_OUTBOX", default = "all")]
    pub outbox: String,
    #[env("HIBIRA_CHAT_MAX_TEXT", default = 4000)]
    pub max_text: usize,
    /// Per-user limits per minute; -1 turns a limit off.
    #[env("HIBIRA_CHAT_SENDS_PER_MINUTE", default = 30)]
    pub sends_per_minute: i64,
    #[env("HIBIRA_CHAT_READS_PER_MINUTE", default = 120)]
    pub reads_per_minute: i64,
}

pub(crate) fn table_prefix() -> String {
    laravel::config()
        .section::<ChatConfig>()
        .table_prefix
        .clone()
}

/// Resolves the signed-in user (and tenant) of a request; `None` is a guest.
pub type IdentityFn =
    Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<Option<Scope>>> + Send + Sync>;

#[derive(Clone)]
struct Hooks {
    identity: IdentityFn,
    names: Option<NamesFn>,
    authorize: Option<AuthorizeFn>,
    removed: Option<RemovedFn>,
    tenancy: bool,
}

/// The service provider. Add it in `with_providers`.
pub struct HibiraChat {
    hooks: Hooks,
}

fn id_string<T: serde::Serialize>(id: &T) -> String {
    match serde_json::to_value(id) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(v) => v.to_string(),
        Err(_) => String::new(),
    }
}

impl HibiraChat {
    /// Chat for the app's signed-in `U` (the session guard, or a request
    /// guard on the route).
    pub fn for_user<U: Authenticatable>() -> Self {
        Self::with_identity(Arc::new(|request: &Request| {
            Box::pin(async move {
                Ok(request
                    .user::<U>()
                    .await?
                    .map(|u| Scope::new(User::new(id_string(&u.auth_id())))))
            })
        }))
    }

    /// Chat with your own identity resolver (it may also set the tenant).
    pub fn with_identity(identity: IdentityFn) -> Self {
        Self {
            hooks: Hooks {
                identity,
                names: None,
                authorize: None,
                removed: None,
                tenancy: false,
            },
        }
    }

    /// Display names for user IDs, shown as `name` on members and messages.
    pub fn names(mut self, f: NamesFn) -> Self {
        self.hooks.names = Some(f);
        self
    }
    /// Your policy hook: an error denies the action with 403.
    pub fn authorize(mut self, f: AuthorizeFn) -> Self {
        self.hooks.authorize = Some(f);
        self
    }
    /// Runs after a member was removed (conversation ID, user ID).
    pub fn removed(mut self, f: RemovedFn) -> Self {
        self.hooks.removed = Some(f);
        self
    }
    /// Scope every query by the tenant your identity resolver sets.
    pub fn tenancy(mut self) -> Self {
        self.hooks.tenancy = true;
        self
    }
}

/// The chat service: inject it as `Inject<Chat>` to use the engine
/// directly (it derefs to [`Service`]).
#[derive(Clone)]
pub struct Chat {
    service: Arc<Service<LaravelStore>>,
    identity: IdentityFn,
}

impl std::ops::Deref for Chat {
    type Target = Service<LaravelStore>;
    fn deref(&self) -> &Self::Target {
        &self.service
    }
}

impl Chat {
    /// The signed-in member of a request.
    pub async fn scope(&self, request: &Request) -> laravel::Result<Option<Scope>> {
        (self.identity)(request).await
    }
}

/// Publishes hints through the app's default broadcast connection (`reverb`
/// pointed at Hibira).
pub struct BroadcastPublisher;

impl Publisher for BroadcastPublisher {
    fn publish<'a>(
        &'a self,
        channel: &'a str,
        event: &'a str,
        data: &'a str,
    ) -> BoxFuture<'a, Result<(), PublishError>> {
        Box::pin(async move {
            let name = channel
                .strip_prefix("private-")
                .unwrap_or(channel)
                .to_string();
            let value: serde_json::Value =
                serde_json::from_str(data).map_err(|_| PublishError::kind("invalid payload"))?;
            broadcast::private(name)
                .send_now(event.to_string(), value)
                .await
                .map(|_| ())
                .map_err(|e| match e.status().as_u16() {
                    s if s >= 400 && s != 500 => PublishError::status(s),
                    _ => PublishError::kind("broadcast failed"),
                })
        })
    }
}

fn limit(n: i64) -> Option<u32> {
    (n >= 0).then(|| n.min(u32::MAX as i64) as u32)
}

impl ServiceProvider for HibiraChat {
    fn config(&self, config: &mut AppConfig, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let cfg = app.config().section::<ChatConfig>().clone();
        let hooks = self.hooks.clone();
        let factory_cfg = cfg.clone();
        app.singleton(move |_app: Container| {
            let (hooks, cfg) = (hooks.clone(), factory_cfg.clone());
            async move {
                let config = Config {
                    prefix: cfg.table_prefix.clone(),
                    tenancy: hooks.tenancy,
                    names: hooks.names.clone(),
                    authorize: hooks.authorize.clone(),
                    removed: hooks.removed.clone(),
                    publisher: Some(Arc::new(BroadcastPublisher)),
                    max_text: cfg.max_text,
                    sends_per_minute: limit(cfg.sends_per_minute),
                    reads_per_minute: limit(cfg.reads_per_minute),
                    ..Config::default()
                };
                let service = Service::new(LaravelStore::new()?, config)
                    .map_err(|e| laravel::abort_with(500, e.to_string()))?;
                Ok(Chat {
                    service: Arc::new(service),
                    identity: hooks.identity.clone(),
                })
            }
        });
        app.migrations().add(migrations());
        app.discover(env!("CARGO_CRATE_NAME"));

        let path = cfg.path.trim_end_matches('/').to_string();
        if cfg.api_group {
            let path = path
                .strip_prefix("/api")
                .filter(|p| !p.is_empty())
                .unwrap_or(&path)
                .to_string();
            app.routing().api(move |route| {
                route.any(&format!("{path}/{{*path}}"), api);
            });
        } else {
            app.routing().web(move |route| {
                route.any(&format!("{path}/{{*path}}"), api);
            });
        }

        if cfg.outbox != "off" {
            let mode = cfg.outbox.clone();
            app.ticks()
                .every(Duration::from_secs(1), outbox_tick)
                .name("hibira-chat.outbox")
                .when(move |host: &Host| match mode.as_str() {
                    "server" => host.is_server(),
                    "worker" => host.is_worker(),
                    _ => true,
                });
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let cfg = app.config().section::<ChatConfig>();
        if cfg.driver != "local" {
            return Err(laravel::abort_with(
                500,
                format!(
                    "HIBIRA_CHAT_DRIVER={:?}: this package only runs the local driver (chat in your database); for Hibira-hosted chat use the Chat API client of the `hibira` crate",
                    cfg.driver
                ),
            ));
        }
        if !matches!(cfg.outbox.as_str(), "all" | "server" | "worker" | "off") {
            return Err(laravel::abort_with(
                500,
                format!(
                    "HIBIRA_CHAT_OUTBOX={:?}: use all, server, worker or off",
                    cfg.outbox
                ),
            ));
        }
        Ok(())
    }
}

/// The chat API (spec/openapi.yaml) under `HIBIRA_CHAT_PATH`.
pub async fn api(Params(path): Params<String>, chat: Inject<Chat>, request: Request) -> Response {
    let scope = match chat.scope(&request).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "hibira chat: identity failed");
            return respond(localchat::Response::error(&ChatError::internal("identity")));
        }
    };
    let body = request.content().map(|b| b.to_vec()).unwrap_or_default();
    let path = format!("/{path}");
    let r = chat
        .handle(
            scope.as_ref(),
            localchat::Request {
                method: request.method().as_str(),
                path: &path,
                query: request.uri().query().unwrap_or(""),
                body: &body,
            },
        )
        .await;
    respond(r)
}

fn respond(r: localchat::Response) -> Response {
    if let Some(e) = &r.internal_error {
        tracing::error!(error = %e, "hibira chat: request failed");
    }
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers: Vec<(&'static str, String)> = r.headers;
    match r.body {
        Some(b) => b.into_response().with_status(status).with_headers(headers),
        None => ().into_response().with_status(status).with_headers(headers),
    }
}

/// Registers the chat channels: `chat.{conversation}` for current members
/// and `chat-user.{user}` for that user. Call it inside the app's
/// `routing.channels(..)`.
pub fn channels(channels: &mut Channels) {
    channels.private("chat.{conversation}", conversation_channel);
    channels.private("chat-user.{user}", user_channel);
}

/// `private-chat.{conversation}`: current members only.
pub async fn conversation_channel(
    Params(conversation): Params<String>,
    chat: Inject<Chat>,
    request: Request,
) -> bool {
    let Ok(Some(scope)) = chat.scope(&request).await else {
        return false;
    };
    chat.authorize_channel(&scope, &format!("private-chat.{conversation}"))
        .await
        .unwrap_or(false)
}

/// `private-chat-user.{user}`: that user only.
pub async fn user_channel(
    Params(user): Params<String>,
    chat: Inject<Chat>,
    request: Request,
) -> bool {
    let Ok(Some(scope)) = chat.scope(&request).await else {
        return false;
    };
    scope.user.id == user
}

/// Publishes one batch of the outbox.
pub async fn outbox_tick(chat: Inject<Chat>) -> laravel::Result<()> {
    chat.publish_outbox(&WorkerOptions::default(), &BroadcastPublisher)
        .await
        .map(|_| ())
        .map_err(|e| laravel::abort_with(500, e.to_string()))
}
