use super::transaction;
use crate::data::PlacementRef;
use crate::error::AdvertisementsError;
use crate::models::Advertisement;
use crate::placements;
use crate::support::resolvers;

/// Runs an advertisement in exactly these placements: others detached, new ones attached
/// (unknown references are skipped, so an all-unknown list detaches everything, as in PHP).
#[derive(Debug, Clone, Copy, Default)]
pub struct SyncPlacements;

impl SyncPlacements {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Syncs `advertisement`'s placements to `placements`.
    ///
    /// # Errors
    ///
    /// A database error (an id that names no placement fails its foreign key); nothing changes then.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let keys = resolvers::placement_keys(placements).await?;
        // One transaction: a failed attach (an id that names no placement) undoes the detach.
        transaction(async || {
            let current = placements::keys_of(advertisement.id).await?;
            let gone: Vec<i64> = current.iter().copied().filter(|key| !keys.contains(key)).collect();
            placements::detach(advertisement.id, &gone).await?;
            placements::attach(advertisement.id, &keys).await
        })
        .await?;
        Ok(advertisement.clone())
    }
}
