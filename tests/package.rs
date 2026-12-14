use std::sync::Arc;

use hibira::localchat::{Scope, User};
use hibira_laravel::{HibiraChat, IdentityFn};
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::testing::prelude::*;
use serde_json::json;

fn identity() -> IdentityFn {
    Arc::new(|request: &Request| {
        let user = request.header("x-user").map(str::to_string);
        Box::pin(async move { Ok(user.map(|u| Scope::new(User::new(u)))) })
    })
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("HIBIRA_CHAT_API_GROUP", "true"),
            ("HIBIRA_CHAT_PATH", "/chat"),
        ])
        .with_providers(|providers| {
            providers.add(HibiraChat::with_identity(identity()));
        })
        .refresh_database()
}

fn create() -> Application {
    configure().create()
}

#[laravel::test(app = create)]
async fn guests_get_401(app: Application) {
    app.get("/api/chat/me").await.assert_status(401);
}

#[laravel::test(app = create)]
async fn members_chat_and_outsiders_get_404(app: Application) {
    let res = app
        .post("/api/chat/conversations")
        .header("x-user", "1")
        .json(json!({ "type": "group", "members": ["2"] }))
        .await;
    res.assert_status(201);
    let id = res.json()["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    app.post(format!("/api/chat/conversations/{id}/messages"))
        .header("x-user", "2")
        .json(json!({ "text": "hello", "client_id": "c1" }))
        .await
        .assert_status(201);
    let page = app
        .get(format!("/api/chat/conversations/{id}/messages"))
        .header("x-user", "1")
        .await;
    page.assert_ok();
    assert_eq!(page.json()["messages"][0]["text"], "hello");
    app.get(format!("/api/chat/conversations/{id}/messages"))
        .header("x-user", "3")
        .await
        .assert_status(404);
}

#[laravel::test]
async fn the_managed_driver_is_refused() {
    let app = configure()
        .with_env("HIBIRA_CHAT_DRIVER", "managed")
        .create();
    let err = app
        .boot()
        .await
        .expect_err("a managed driver must not start");
    assert!(
        err.to_string().contains("only runs the local driver"),
        "{err}"
    );
}
