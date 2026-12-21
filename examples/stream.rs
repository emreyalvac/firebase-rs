use std::env;

use firebase_rs::Firebase;

#[tokio::main]
async fn main() {
    let url = env::var("FIREBASE_URL")
        .unwrap_or_else(|_| "https://YOUR_PROJECT.firebaseio.com".to_owned());
    let path = env::var("FIREBASE_PATH").unwrap_or_else(|_| "users".to_owned());

    let firebase =
        Firebase::new(&url).expect("Invalid Firebase URL (must start with https://)");

    let target = firebase.at(&path);
    println!("Target URI: {}", target.get_uri());

    match target.get_as_string().await {
        Ok(res) => println!("Initial GET response: {}", res.data),
        Err(err) => eprintln!("Initial GET failed: {err}"),
    }

    println!("Listening for realtime SSE events (Ctrl+C to stop)...");
    let events = target
        .with_realtime_events()
        .expect("Failed to initialize SSE client");

    events
        .listen(
            |event_type, data| {
                println!("[EVENT] type={event_type:?} data={data:?}");
            },
            |err| {
                eprintln!("[ERROR] {err}");
            },
            true,
        )
        .await;
}
