# firebase-rs

[![Crates.io](https://img.shields.io/crates/v/firebase-rs.svg)](https://crates.io/crates/firebase-rs)
[![Downloads](https://img.shields.io/crates/d/firebase-rs.svg)](https://crates.io/crates/firebase-rs)
[![docs.rs](https://docs.rs/firebase-rs/badge.svg)](https://docs.rs/firebase-rs)
[![MSRV](https://img.shields.io/badge/MSRV-1.85+-blue.svg)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

An async Rust client for the **Firebase Realtime Database** REST and Streaming (Server-Sent Events) API.

---

## Features

- **Async CRUD Operations** — `get`, `get_as_string`, `set`, `set_with_key`, `update`, and `delete`
- **Typed Serialization** — Generic `serde::Serialize` / `serde::de::DeserializeOwned` payloads
- **Realtime Streaming (SSE)** — Built on `reqwest-eventsource`, offering both callback-based `.listen()` and async `futures::Stream` (`.stream()`) interfaces
- **Query Builder** — Chainable `order_by`, `start_at`, `end_at`, `equal_to`, `limit_to_first`, `limit_to_last`, `shallow`, and `format` parameters
- **Connection Pooling & Custom HTTP Clients** — Reuses a single `reqwest::Client` across clones, `.at()`, `.with_params()`, and SSE streams; supports custom clients via `Firebase::with_client`
- **Authentication** — Built-in `auth` query parameter support via `Firebase::auth`

---

## Installation

Requires Rust **1.85+** (Edition 2024).

```toml
[dependencies]
firebase-rs = "3.0"
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Full API reference: **[docs.rs/firebase-rs](https://docs.rs/firebase-rs)**

---

## Quick Start

```rust
use std::collections::HashMap;
use firebase_rs::Firebase;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
struct User {
    name: String,
    age: u32,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let firebase = Firebase::new("https://myfirebase.firebaseio.com")?;
    let mut users = firebase.at("users");

    let user = User {
        name: "Ada".to_string(),
        age: 36,
    };

    // Create with a custom key (PUT /users/ada.json)
    users.set_with_key("ada", &user).await?;

    // Read a single record (GET /users/ada.json)
    let ada: User = users.at("ada").get().await?;
    println!("User: {ada:?}");

    // Read all records (GET /users.json)
    let all_users: HashMap<String, User> = users.get().await?;
    println!("All users: {all_users:?}");

    Ok(())
}
```

---

## Usage

### Connecting

```rust
use firebase_rs::Firebase;

// Without auth
let firebase = Firebase::new("https://myfirebase.firebaseio.com")?;

// With auth token / secret
let firebase = Firebase::auth("https://myfirebase.firebaseio.com", "AUTH_KEY")?;

// With a custom reqwest::Client (timeouts, proxies, TLS config, etc.)
let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(10))
    .build()?;
let firebase = Firebase::with_client("https://myfirebase.firebaseio.com", client)?;
```

### Navigating Nested Paths

```rust
let firebase = Firebase::new("https://myfirebase.firebaseio.com")?
    .at("users")
    .at("USER_ID")
    .at("profile");
```

### Reading Data

```rust
use std::collections::HashMap;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
struct User {
    name: String,
}

// Raw JSON string
let raw = firebase.at("users").get_as_string().await?;

// Single record
let user = firebase.at("users").at("USER_ID").get::<User>().await?;

// Collection
let users = firebase.at("users").get::<HashMap<String, User>>().await?;
```

### Writing, Updating & Deleting Data

```rust
let user = User { name: "Ada".to_string() };

// Push with Firebase-generated ID (POST)
firebase.at("users").set(&user).await?;

// Set with custom key (PUT)
let mut users = firebase.at("users");
users.set_with_key("myKey", &user).await?;

// Partial update (PATCH)
firebase.at("users").at("myKey").update(&user).await?;

// Delete (DELETE)
firebase.at("users").at("myKey").delete().await?;
```

### Query Parameters

```rust
let query = firebase
    .at("users")
    .with_params()
    .order_by("\"age\"")
    .start_at(18)
    .limit_to_first(10)
    .finish();

let users = query.get::<HashMap<String, User>>().await?;
```

### Realtime Streaming (Server-Sent Events)

#### Callback API (`.listen()`)

```rust
let stream = firebase.at("users").with_realtime_events().unwrap();

stream
    .listen(
        |event_type, data| {
            println!("Event: {event_type} | Data: {data:?}");
        },
        |err| {
            eprintln!("Stream error: {err}");
        },
        false, // set to true to also receive `keep-alive` events
    )
    .await;
```

#### Async `Stream` API (`.stream()`)

```rust
use futures_util::StreamExt;

let mut stream = firebase
    .at("users")
    .with_realtime_events()
    .unwrap()
    .stream(false);

while let Some(event) = stream.next().await {
    match event {
        Ok((event_type, data)) => println!("Event: {event_type} | Data: {data:?}"),
        Err(err) => eprintln!("Stream error: {err}"),
    }
}
```

---

## Upgrading from v2 to v3

- **Rust 1.85+ (Edition 2024)** is now required.
- **SSE backend switched to `reqwest-eventsource`:** `ServerEvents::listen` and `ServerEvents::stream` now yield `firebase_rs::ServerEventError` instead of `eventsource_client::Error`. Type-inferred closures (`|err| ...`) continue to work without changes.
- **Bug fixes & performance:** `Firebase` now reuses a shared `reqwest::Client`, `Params` no longer duplicates query parameters when chained, and `set_with_key` no longer mutates `self`'s URI.

---

## Contributors

Thanks goes to these wonderful people ✨

<a href="https://github.com/emreyalvac/firebase-rs/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=emreyalvac/firebase-rs" />
</a>

## License

Licensed under the [MIT License](LICENSE).
