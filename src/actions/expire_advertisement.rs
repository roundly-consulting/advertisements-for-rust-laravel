use laravel::model::update;
use laravel::time::Timestamp;

use crate::error::AdvertisementsError;
use crate::events::AdvertisementExpired;
use crate::models::advertisement::status_at;
use crate::models::{Advertisement, now, second};

/// Sets an advertisement's expiry to `at` (default: now). The status column snapshots what the
/// new date gives: expired for a moment that has come, the publish-date status for a future one
/// (lifting an earlier `expired`), archived for an archived ad. Dispatches
/// [`AdvertisementExpired`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ExpireAdvertisement;

impl ExpireAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Expires `advertisement`; the ad as saved.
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
        let expires_at = Some(at.map_or(now, second));
        let mut saved = advertisement.clone();
        let status = status_at(saved.status, saved.published_at, expires_at, now);
        update!(saved { expires_at, status }).await?;
        AdvertisementExpired {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
