//! What every part of nosh shares: the frames spoken on the socket, what the
//! daemon knows of each shell, the interface a feature implements, and the
//! cached views of the disk (commands in `PATH`, paths that exist).

pub mod commands;
pub mod disk;
pub mod frame;
pub mod net;
pub mod runtime;
pub mod service;
pub mod shell;
pub mod sys;

pub use frame::{Decoder, Frame, FrameError};
pub use service::{Call, Reply, Service, Session, Shared};
pub use shell::{Shell, Var};

/// The protocol's number. Raised only when an old plugin could not talk to a
/// new daemon any more; adding a request kind does not raise it.
pub const PROTOCOL: u32 = 1;

/// The version of the binary, compared with the plugin's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
