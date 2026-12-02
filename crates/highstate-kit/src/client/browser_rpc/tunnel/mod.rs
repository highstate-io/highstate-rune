//! Authenticated WebSocket upgrade client, negotiated stream controller, per-origin HTTP/1.1
//! keep-alive pool, and loopback tunnel proxy for remote browser attachments.

pub mod client;
mod pool;
pub mod proxy;
mod pump;
mod stream;
