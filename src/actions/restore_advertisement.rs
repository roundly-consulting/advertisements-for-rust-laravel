use laravel::model::update;
use laravel::time::Timestamp;

use crate::error::AdvertisementsError;
use crate::models::Advertisement;

/// Restores a soft-deleted advertisement (Eloquent's `restore()` in the PHP twin).
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreAdvertisement;

impl RestoreAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Restores `advertisement`; the ad as saved.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let mut saved = advertisement.clone();
        let deleted_at: Option<Timestamp> = None;
        update!(saved { deleted_at }).await?;
        Ok(saved)
    }
}
