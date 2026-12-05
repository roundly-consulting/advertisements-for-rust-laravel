use laravel::model::update;

use crate::enums::AdvertisementStatus;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementArchived;
use crate::models::Advertisement;

/// Archives an advertisement: status `archived`, which the dates no longer move. Dispatches
/// [`AdvertisementArchived`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ArchiveAdvertisement;

impl ArchiveAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Archives `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let mut saved = advertisement.clone();
        let status = AdvertisementStatus::Archived;
        update!(saved { status }).await?;
        AdvertisementArchived {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
