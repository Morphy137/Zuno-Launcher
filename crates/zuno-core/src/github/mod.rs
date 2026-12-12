//! The GitHub widget's model and API: what the pull-request queries return ([`api`]), the shapes
//! the surfaces draw ([`model`]), the contribution streak ([`streak`]) and the changes worth a
//! notification ([`notify`]). Requests are sent with [`crate::net`]; the token lives in
//! Credential Manager.

pub mod api;
#[cfg(any(test, debug_assertions))]
pub mod fixtures;
pub mod model;
pub mod notify;
pub mod streak;

/// Credential Manager entry of the token (see [`crate::net::credentials::target`]).
pub const CREDENTIAL: &str = "github";

/// The permissions a fine-grained token needs, for the settings text.
pub const PERMISSIONS: [(&str, &str); 6] = [
    ("Metadata", "read"),
    ("Pull requests", "read"),
    ("Commit statuses", "read"),
    ("Checks", "read"),
    ("Issues", "read"),
    ("Actions", "read · write to re-run"),
];
