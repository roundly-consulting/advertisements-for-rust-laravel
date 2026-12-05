use laravel::model::update;
use laravel::time::Timestamp;

use crate::enums::AdvertisementStatus;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementUnpublished;
use crate::models::Advertisement;

/// Takes an advertisement back to draft: no publish moment, status `draft`. Dispatches
/// [`AdvertisementUnpublished`].
#[derive(Debug, Clone, Copy, Default)]
pub struct UnpublishAdvertisement;

impl UnpublishAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Unpublishes `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let mut saved = advertisement.clone();
        let published_at: Option<Timestamp> = None;
        let status = AdvertisementStatus::Draft;
        update!(saved { published_at, status }).await?;
        AdvertisementUnpublished {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
