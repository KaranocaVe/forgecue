//! Minimal quickstart showing how to embed ForgeCue Core in any Rust application.

use forgecue::{Engine, EngineConfig, EventStreamItem};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Engine::builder()
        .config(EngineConfig::ephemeral())
        .build()?;

    let (initial_snapshot, mut events) = engine.events().subscribe_with_snapshot();
    println!(
        "Initial snapshot: revision={}, accounts={}, unread={}",
        initial_snapshot.revision,
        initial_snapshot.accounts.len(),
        initial_snapshot.unread_count
    );

    engine.start().await?;

    if let Some(EventStreamItem::Event(ev)) = events.recv().await {
        println!("Observed live event at revision {}: {ev:?}", ev.revision());
    }

    let notifications = engine.notifications().list();
    println!("Active notifications: {}", notifications.len());

    engine.shutdown().await?;
    Ok(())
}
