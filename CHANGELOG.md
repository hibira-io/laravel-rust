# Changelog

## 0.1.0-preview.1 (2026-12-14)

- Uses the released `hibira` 0.3 crate from crates.io.
- First Preview: customer-managed chat for Laravel Rust 0.3.0. Service provider, migrations, the chat spec 1.1 routes (web or api group), `chat.{conversation}` / `chat-user.{user}` channels, a transactional outbox published by a tick through the `reverb` connection, and `hibira-chat:*` commands.
