use crate::creatives;
use crate::error::AdvertisementsError;
use crate::events::AdvertisementDeleted;
use crate::models::Advertisement;

/// Deletes an advertisement for good (Eloquent's `forceDelete()` with the package's hooks): its
/// creatives (trashed media too) and files go, then the row, whose join rows and tracking rows
/// cascade (and whose slug history sluggable purges). Dispatches [`AdvertisementDeleted`], as the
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
    /// A media or database error.
    pub async fn execute(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        creatives::delete_creatives(advertisement).await?;
        advertisement.clone().delete().await?;
        AdvertisementDeleted {
            advertisement: advertisement.clone(),
        }
        .dispatch()
        .await?;
        Ok(())
    }
}
