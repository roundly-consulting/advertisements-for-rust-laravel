use super::transaction;
use crate::data::PlacementRef;
use crate::error::AdvertisementsError;
use crate::models::Advertisement;
use crate::placements;
use crate::support::resolvers;

/// Runs an advertisement in more placements (Eloquent's `syncWithoutDetaching`): unknown
/// references are skipped, existing join rows are left alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct AttachPlacements;

impl AttachPlacements {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Attaches `placements` to `advertisement`.
    ///
    /// # Errors
    ///
    /// A database error (an id that names no placement fails its foreign key, as in PHP); nothing
    /// is attached then.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let keys = resolvers::placement_keys(placements).await?;
        // All or nothing, as PHP's one multi-row insert: a failing id leaves no row behind.
        transaction(async || placements::attach(advertisement.id, &keys).await).await?;
        Ok(advertisement.clone())
    }
}
