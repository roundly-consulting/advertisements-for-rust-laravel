use super::ForceDeleteAdvertisement;
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, now};

/// Deletes every advertisement whose expiry has come, trashed ones too, for good (the PHP model's
/// `Prunable`, run by `model:prune`; here `laravel advertisements:prune`). Returns how many went.
/// As Laravel's `pruneAll`, an ad that fails to go is reported and the run carries on, so one bad
/// row never blocks the others. An ad counts once its row is gone, even when an
/// [`AdvertisementDeleted`](crate::events::AdvertisementDeleted) listener then fails (reported).
#[derive(Debug, Clone, Copy, Default)]
pub struct PruneExpiredAdvertisements {
    delete: ForceDeleteAdvertisement,
}

impl PruneExpiredAdvertisements {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            delete: ForceDeleteAdvertisement::new(),
        }
    }

    /// Prunes in batches of `chunk` (0: 1000), by id.
    ///
    /// # Errors
    ///
    /// A database error listing the ads.
    pub async fn execute(&self, chunk: u64) -> Result<u64, AdvertisementsError> {
        let chunk = if chunk == 0 { 1000 } else { chunk };
        let cutoff = now();
        let mut pruned = 0_u64;
        let mut after = 0_i64;
        loop {
            let batch = Advertisement::query()
                .filter(
                    Advertisement::expires_at.is_not_null()
                        & Advertisement::expires_at.le(Some(cutoff))
                        & Advertisement::id.gt(after),
                )
                .order_by(Advertisement::id.asc())
                .limit(chunk)
                .get()
                .await?;
            let Some(last) = batch.last() else {
                break;
            };
            after = last.id;
            for advertisement in &batch {
                // The ad counts once its row is gone; a failing listener is reported on its own.
                match self.delete.delete(advertisement).await {
                    Ok(()) => {
                        pruned += 1;
                        if let Err(error) = ForceDeleteAdvertisement::announce(advertisement).await {
                            laravel::report(crate::error::framework(error));
                        }
                    }
                    Err(error) => laravel::report(crate::error::framework(error)),
                }
            }
        }
        Ok(pruned)
    }
}
