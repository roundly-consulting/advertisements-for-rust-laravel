use crate::creatives;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementDeleted;
use crate::models::Advertisement;

/// Deletes an advertisement for good (Eloquent's `forceDelete()` with the package's hooks): the
/// row goes first, its join rows and tracking rows cascading (and its slug history purged by
/// sluggable), then its creatives (trashed media too) and files, as the PHP `forceDeleted` hook
/// cleans up after the row is gone. A failed cleanup is reported, never returned: the ad is gone. Dispatches [`AdvertisementDeleted`], as the
/// PHP twin's delete path does.
#[derive(Debug, Clone, Copy, Default)]
pub struct ForceDeleteAdvertisement;

impl ForceDeleteAdvertisement {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Deletes `advertisement` and what hangs on it.
    ///
    /// # Errors
    ///
    /// A database error deleting the row (its creatives are then untouched).
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        self.delete(advertisement).await?;
        Self::announce(advertisement).await
    }

    /// Deletes the row, then its creatives (a failed cleanup is reported).
    pub(crate) async fn delete(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        advertisement.clone().delete().await?;
        if let Err(error) = creatives::delete_creatives(advertisement).await {
            laravel::report(crate::error::framework(error));
        }
        Ok(())
    }

    /// Dispatches [`AdvertisementDeleted`] for a deleted row.
    pub(crate) async fn announce(advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        AdvertisementDeleted {
            advertisement: advertisement.clone(),
        }
        .dispatch()
        .await?;
        Ok(())
    }
}
