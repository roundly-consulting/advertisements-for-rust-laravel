use laravel::db::Builder;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;

use crate::data::{AdvertisementData, ImpressionData, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementEvent};
use crate::targeting::Viewer;

/// Everything the package offers an application (the PHP `Advertisements` facade). The
/// [`AdvertisementsManager`](crate::AdvertisementsManager) implements it; a test swaps in
/// [`AdvertisementsFake`](crate::AdvertisementsFake).
#[async_trait]
pub trait AdvertisementsApi: Send + Sync {
    /// Creates an advertisement.
    async fn create(&self, data: AdvertisementData) -> Result<Advertisement, AdvertisementsError>;

    /// Edits an advertisement.
    async fn update(
        &self,
        advertisement: &Advertisement,
        data: AdvertisementData,
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Publishes it at `at` (default: now; a future moment schedules it).
    async fn publish(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Takes it back to draft.
    async fn unpublish(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError>;

    /// Sets its expiry (default: now).
    async fn expire(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Archives it.
    async fn archive(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError>;

    /// Soft-deletes it.
    async fn delete(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError>;

    /// Restores a soft-deleted ad.
    async fn restore(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError>;

    /// Deletes it for good, with its creatives.
    async fn force_delete(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError>;

    /// Deletes every expired ad for good, in batches of `chunk`; how many went.
    async fn prune(&self, chunk: u64) -> Result<u64, AdvertisementsError>;

    /// Every kept advertisement.
    fn query(&self) -> Builder<Advertisement> {
        Advertisement::query().filter(Advertisement::kept())
    }

    /// The ads being served (published, not expired).
    fn active(&self) -> Builder<Advertisement> {
        self.query().filter(Advertisement::active())
    }

    /// The ads being served in `placement`.
    async fn in_placement(&self, placement: &PlacementRef) -> Result<Builder<Advertisement>, AdvertisementsError>;

    /// The ads being served in `placement` that targeting lets `viewer` see (an IP is located
    /// first; none: an unknown viewer). With `ADVERTISEMENTS_GEO_TARGETING` off, every ad served
    /// there.
    async fn targeted_in(
        &self,
        placement: &PlacementRef,
        viewer: Option<Viewer>,
    ) -> Result<Builder<Advertisement>, AdvertisementsError>;

    /// A random ad being served (in `placement`, when given).
    async fn random(&self, placement: Option<&PlacementRef>) -> Result<Option<Advertisement>, AdvertisementsError>;

    /// The markup for `advertisement` in `placement` (the bound
    /// [`CreativeRenderer`](crate::CreativeRenderer)).
    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError>;

    /// Runs the ad in more placements.
    async fn attach_placements_to(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Takes the ad out of placements.
    async fn detach_placements_from(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Runs the ad in exactly these placements.
    async fn sync_placements_of(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError>;

    /// Records an impression (none when buffered on the queue).
    async fn track_impression(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError>;

    /// Records a click (none when buffered on the queue).
    async fn track_click(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError>;
}
