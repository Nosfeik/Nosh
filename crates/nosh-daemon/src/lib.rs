//! The daemon: one per user, started by the first shell that needs it, gone
//! by itself after a while without work.
//!
//! A thread waits for connections and one more waits for each shell; all of
//! them sleep in the kernel, so it costs nothing while nobody types. The
//! features are [`Service`]s; what is here are the requests that belong to
//! none of them: `hello`, `context`, `var`, `config`, `status`, `quit`.

mod client;
mod server;

pub use client::{Client, quit, up};
pub use server::{Options, run};
