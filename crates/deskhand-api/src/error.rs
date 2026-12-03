//! Errors returned by the API client.

use reqwest::StatusCode;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid Zammad URL: {0}")]
    InvalidUrl(String),
    /// 401: the token is wrong, expired or revoked.
    #[error("Zammad rejected the token")]
    Unauthorized,
    /// 403: the token lacks the permission (for example `ticket.agent`) or the agent cannot see that object.
    #[error("not allowed: {0}")]
    Forbidden(String),
    #[error("Zammad answered {status}: {message}")]
    Status { status: StatusCode, message: String },
    #[error("could not reach Zammad: {0}")]
    Http(#[from] reqwest::Error),
    /// The client was made read-only (`Client::read_only`) and a call would have changed something.
    #[error("read-only mode: changes are not sent")]
    ReadOnly,
    #[error("unexpected answer from Zammad: {0}")]
    Decode(#[from] serde_json::Error),
}
