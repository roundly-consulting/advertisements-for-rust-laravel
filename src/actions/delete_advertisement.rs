use laravel::model::update;

use crate::error::AdvertisementsError;
use crate::events::AdvertisementDeleted;
use crate::models::{Advertisement, now};

/// Soft-deletes an advertisement (the PHP `DeleteAdvertisement` on a `SoftDeletes` model): its
/// `deleted_at` is set and every package read leaves it out. Dispatches [`AdvertisementDeleted`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteAdvertisement;

impl DeleteAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Trashes `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let mut saved = advertisement.clone();
        let deleted_at = Some(now());
        // Quietly, as Eloquent's soft delete is a plain query update: no `Updated` event.
        update!(saved { deleted_at }).quietly().await?;
        AdvertisementDeleted {
            advertisement: saved.clone(),
        }
        .dispatch()
        .await?;
        Ok(saved)
    }
}
