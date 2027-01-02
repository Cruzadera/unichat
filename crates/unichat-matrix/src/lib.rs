//! A [`MessagingBackend`](unichat_core::MessagingBackend) over the Matrix
//! client API, for a backend running on this computer.
//!
//! Rooms must not be end-to-end encrypted, which holds for the rooms that
//! TuiMessenger bridges.

mod api;
mod backend;
mod forward;
mod history;
mod html;
mod location;
mod mention;
mod provisioning;
mod room;
mod session;
mod unread;
mod upload;

pub use backend::{MatrixBackend, RetryDelay};
pub use session::{LoginError, ServerInfo, Session, login, logout, server_info};
