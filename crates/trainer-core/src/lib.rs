//! Everything chess-trainer knows about chess, with no UI code.
//!
//! * [`scenario`] loads the data files that describe what can be practiced.
//! * [`session`] tracks one game: moves, takebacks, results, opening book.
//! * [`engine`] talks to Stockfish (or any UCI engine) in a separate process.
//! * [`features`] and [`coach`] turn positions into explanations.
//! * [`trainer`] ties these together and is what the app calls.

pub mod coach;
pub mod engine;
pub mod features;
pub mod scenario;
pub mod session;
pub mod setup;
pub mod trainer;

/// Errors are shown to the user as they are, so they are written as sentences.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Engine(String),
    #[error(
        "Training isn't available on phones and tablets yet, because it needs Stockfish. \
         You can still play a two-player game."
    )]
    NoEngineSupport,
    #[error("{0}")]
    Invalid(String),
    #[error("There is no game in progress.")]
    NoGame,
    #[error("The position changed while the engine was thinking.")]
    Stale,
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
