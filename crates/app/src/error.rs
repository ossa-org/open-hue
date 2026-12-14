use open_hue_domain::DomainError;
use thiserror::Error;

/// Why something did not work, in words for a person.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HueError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error("press the round button on the bridge first")]
    ButtonNotPressed,
    #[error("the bridge does not answer")]
    Unreachable,
    #[error("another device answers at the address of the bridge")]
    Stranger,
    #[error("the bridge no longer knows this app, so pair it again")]
    Refused,
    #[error("this bridge is too old for this app")]
    TooOld,
    #[error("a bridge is only looked for at home")]
    NotAtHome,
    #[error("there is no such {0}")]
    NotFound(&'static str),
    #[error("the bridge did not do it: {0}")]
    NotDone(String),
    #[error("the bridges were not kept: {0}")]
    Store(String),
}

impl HueError {
    /// A short name that stays the same when the words change.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Domain(_) => "invalid",
            Self::ButtonNotPressed => "button-not-pressed",
            Self::Unreachable => "unreachable",
            Self::Stranger => "stranger",
            Self::Refused => "refused",
            Self::TooOld => "too-old",
            Self::NotAtHome => "not-at-home",
            Self::NotFound(_) => "not-found",
            Self::NotDone(_) => "not-done",
            Self::Store(_) => "store",
        }
    }
}
