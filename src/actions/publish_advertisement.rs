use laravel::model::update;
use laravel::time::Timestamp;

use crate::enums::AdvertisementStatus;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementPublished;
use crate::models::{Advertisement, now, second};

/// Publishes an advertisement at `at` (default: now): scheduled for a future moment, published
/// otherwise. Dispatches [`AdvertisementPublished`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PublishAdvertisement;

impl PublishAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Publishes `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError> {
        let now = now();
        let at = at.map_or(now, second);
        let status = if at > now {
            AdvertisementStatus::Scheduled
        } else {
            AdvertisementStatus::Published
        };
        let mut saved = advertisement.clone();
        let published_at = Some(at);
        update!(saved { published_at, status }).await?;
        AdvertisementPublished {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
