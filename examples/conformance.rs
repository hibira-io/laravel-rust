//! A Laravel Rust app serving the chat for the shared conformance suite.
//!
//! ```sh
//! export APP_ENV=local APP_KEY=base64:... HIBIRA_CHAT_API_GROUP=true HIBIRA_CHAT_PATH=/chat
//! export DB_CONNECTION=sqlite DATABASE_URL='sqlite:///tmp/chat.sqlite?mode=rwc'
//! cargo run --example conformance --features sqlite -- migrate:fresh
//! cargo run --example conformance --features sqlite -- serve
//! ```
//!
//! Bearer tokens token-a, token-b, token-c (tenant t1) and token-t (tenant
//! t2) are users 1, 2, 3 and 4.

use std::collections::HashMap;
use std::process::ExitCode;
use std::sync::Arc;

use hibira::localchat::{NamesFn, Scope, User};
use hibira_laravel::{HibiraChat, IdentityFn};
use laravel::Application;
use laravel::broadcast::Channels;
use laravel::http::Request;
use laravel::http::middleware::PreventRequestForgery;

const USERS: &[(&str, &str, &str, &str)] = &[
    ("token-a", "1", "Ada", "t1"),
    ("token-b", "2", "Bo", "t1"),
    ("token-c", "3", "Cy", "t1"),
    ("token-t", "4", "Tia", "t2"),
];

fn main() -> ExitCode {
    let identity: IdentityFn = Arc::new(|request: &Request| {
        let token = request.bearer_token().unwrap_or("").to_string();
        Box::pin(async move {
            Ok(USERS.iter().find(|u| u.0 == token).map(|u| {
                Scope::new(User {
                    id: u.1.into(),
                    name: u.2.into(),
                    avatar_url: None,
                })
                .with_tenant(u.3)
            }))
        })
    });
    let names: NamesFn = Arc::new(|_ids| {
        Box::pin(async {
            Ok(USERS
                .iter()
                .map(|u| {
                    (
                        u.1.to_string(),
                        User {
                            id: u.1.into(),
                            name: u.2.into(),
                            avatar_url: None,
                        },
                    )
                })
                .collect::<HashMap<_, _>>())
        })
    });
    Application::configure()
        .with_providers(move |providers| {
            providers.add(
                HibiraChat::with_identity(identity.clone())
                    .names(names.clone())
                    .tenancy(),
            );
        })
        .with_routing(|routing, _| {
            routing.channels(|channels: &mut Channels| hibira_laravel::channels(channels));
        })
        .with_middleware(|middleware, _| {
            // bearer-token clients call /broadcasting/auth without a CSRF token
            middleware.replace(PreventRequestForgery::new().except(["broadcasting/auth"]));
        })
        .run()
}
