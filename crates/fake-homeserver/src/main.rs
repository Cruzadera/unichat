//! Runs the fake homeserver until interrupted, to try UniChat's login by hand.

use std::time::{SystemTime, UNIX_EPOCH};

use fake_homeserver::{Homeserver, PASSWORD, USER_NAME, sample_sync};

/// Not 8008, where a real TuiMessenger backend listens.
const PORT: u16 = 18008;

fn main() -> std::io::Result<()> {
    let server = Homeserver::start_on(PORT)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    server.set_first_sync(sample_sync(now));
    println!("Fake homeserver with invented conversations. Press Ctrl+C to stop.");
    println!("Address:  {}", server.url);
    println!("User:     {USER_NAME}");
    println!("Password: {PASSWORD}");
    loop {
        std::thread::park();
    }
}
