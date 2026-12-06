//! The package's one error type, with the PHP twin's exception messages (the PHP package ships no
//! translations, so they stay English).

use media_library_for_rust_laravel::MediaError;
use money_for_rust_laravel::MoneyError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use sluggable_for_rust_laravel::SluggableError;

use crate::enums::AdvertisementStatus;

/// Everything the advertisements API can fail with.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum AdvertisementsError {
    /// `AdvertisementNotActive`: tracking an ad that isn't live.
    #[error("Advertisement [{id}] is not live ({status}).")]
    #[status(409)]
    NotActive {
        /// The ad.
        id: i64,
        /// Its status now.
        status: AdvertisementStatus,
    },

    /// `AdvertisementNotInPlacement`: tracking an ad in a placement it doesn't run in.
    #[error("Advertisement [{id}] does not run in placement [{placement}].")]
    #[status(404)]
    NotInPlacement {
        /// The ad.
        id: i64,
        /// The placement as given (a model's slug, an id, a key).
        placement: String,
    },

    /// The configured text-ad view doesn't exist (the PHP `InvalidArgumentException`).
    #[error("View [{0}] not found.")]
    #[status(500)]
    ViewNotFound(String),

    /// A host model reference whose key doesn't fit the author columns: integers in canonical
    /// form (`ADVERTISEMENTS_KEY_TYPE=bigint`), or UUIDs / ULIDs with the `uuid-keys` /
    /// `ulid-keys` feature.
    #[error("Only {} model keys are supported, [{}#{}] given.", crate::keys::described(), .0.kind, .0.id)]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// A price the money library refuses (an unknown currency, too many decimals, …).
    #[error("{0}")]
    #[status(422)]
    Money(laravel::Error),

    /// A slug the sluggable library refuses (a taken slug given by hand, …).
    #[error("{0}")]
    #[status(422)]
    Slug(laravel::Error),

    /// The media library refused a creative.
    #[error("{0}")]
    #[status(422)]
    Media(laravel::Error),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database, the queue, a view or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for AdvertisementsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ConfigError> for AdvertisementsError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<MoneyError> for AdvertisementsError {
    fn from(error: MoneyError) -> Self {
        Self::Money(laravel::Error::from(error))
    }
}

impl From<SluggableError> for AdvertisementsError {
    fn from(error: SluggableError) -> Self {
        Self::Slug(laravel::Error::from(error))
    }
}

impl From<MediaError> for AdvertisementsError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::Framework(inner) => Self::lift(inner),
            other => Self::Media(laravel::Error::from(other)),
        }
    }
}

impl AdvertisementsError {
    /// The package error inside a framework error (one that crossed a transaction, a hook or a
    /// listener), the money / slug / media error it carries, else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(own) = error.downcast_ref::<Self>() {
            return own.clone();
        }
        if error.downcast_ref::<SluggableError>().is_some() {
            return Self::Slug(error);
        }
        if error.downcast_ref::<MoneyError>().is_some() {
            return Self::Money(error);
        }
        if error.downcast_ref::<MediaError>().is_some() {
            return Self::Media(error);
        }
        Self::Framework(error)
    }

    /// The sluggable error, when a slug was refused.
    #[must_use]
    pub fn slug(&self) -> Option<&SluggableError> {
        match self {
            Self::Slug(error) => error.downcast_ref::<SluggableError>(),
            _ => None,
        }
    }

    /// The money error, when a price was refused.
    #[must_use]
    pub fn money(&self) -> Option<&MoneyError> {
        match self {
            Self::Money(error) => error.downcast_ref::<MoneyError>(),
            _ => None,
        }
    }

    /// The media library's error, when it refused a creative.
    #[must_use]
    pub fn media(&self) -> Option<&MediaError> {
        match self {
            Self::Media(error) => error.downcast_ref::<MediaError>(),
            _ => None,
        }
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped.
pub(crate) fn framework(error: AdvertisementsError) -> laravel::Error {
    match error {
        AdvertisementsError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}
