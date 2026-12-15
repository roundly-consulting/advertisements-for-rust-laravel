use super::transaction;
use crate::data::PlacementRef;
use crate::error::AdvertisementsError;
use crate::models::Advertisement;
use crate::placements;
use crate::support::resolvers;

/// Takes an advertisement out of placements (unknown references are skipped).
#[derive(Debug, Clone, Copy, Default)]
pub struct DetachPlacements;

impl DetachPlacements {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Detaches `placements` from `advertisement`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let keys = resolvers::placement_keys(placements).await?;
        transaction(async || placements::detach(advertisement.id, &keys).await).await?;
        Ok(advertisement.clone())
    }
}
