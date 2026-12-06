use std::sync::Arc;

use laravel::db::Builder;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;

use crate::actions::{
    ArchiveAdvertisement, AttachPlacements, CreateAdvertisement, DeleteAdvertisement, DetachPlacements,
    ExpireAdvertisement, ForceDeleteAdvertisement, PruneExpiredAdvertisements, PublishAdvertisement, RecordClick,
    RecordImpression, RestoreAdvertisement, SyncPlacements, UnpublishAdvertisement, UpdateAdvertisement,
};
use crate::config::AdvertisementsConfig;
use crate::contract::AdvertisementsApi;
use crate::creatives::{CreativeRenderer, CreativeResolver};
use crate::data::{AdvertisementData, ImpressionData, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementEvent};
use crate::scopes::AdvertisementQuery;
use crate::support::location::LocationResolver;
use crate::targeting::Viewer;

/// The package's API: thin methods that run an action each.
#[derive(Debug, Clone, Copy, Default)]
pub struct AdvertisementsManager;

#[async_trait]
impl AdvertisementsApi for AdvertisementsManager {
    async fn create(&self, data: AdvertisementData) -> Result<Advertisement, AdvertisementsError> {
        CreateAdvertisement::new().execute(data).await
    }

    async fn update(
        &self,
        advertisement: &Advertisement,
        data: AdvertisementData,
    ) -> Result<Advertisement, AdvertisementsError> {
        UpdateAdvertisement::new().execute(advertisement, data).await
    }

    async fn publish(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError> {
        PublishAdvertisement::new().execute(advertisement, at).await
    }

    async fn unpublish(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        UnpublishAdvertisement::new().execute(advertisement).await
    }

    async fn expire(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError> {
        ExpireAdvertisement::new().execute(advertisement, at).await
    }

    async fn archive(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        ArchiveAdvertisement::new().execute(advertisement).await
    }

    async fn delete(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        DeleteAdvertisement::new().execute(advertisement).await
    }

    async fn restore(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        RestoreAdvertisement::new().execute(advertisement).await
    }

    async fn force_delete(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        ForceDeleteAdvertisement::new().execute(advertisement).await
    }

    async fn prune(&self, chunk: u64) -> Result<u64, AdvertisementsError> {
        PruneExpiredAdvertisements::new().execute(chunk).await
    }

    async fn in_placement(&self, placement: &PlacementRef) -> Result<Builder<Advertisement>, AdvertisementsError> {
        self.active().for_placement(placement).await
    }

    async fn targeted_in(
        &self,
        placement: &PlacementRef,
        viewer: Option<Viewer>,
    ) -> Result<Builder<Advertisement>, AdvertisementsError> {
        let query = self.in_placement(placement).await?;
        if !AdvertisementsConfig::current().geo_targeting {
            return Ok(query);
        }
        let viewer = LocationResolver::default().viewer(viewer).await;
        query.targeted_at(viewer.as_ref()).await
    }

    async fn random(&self, placement: Option<&PlacementRef>) -> Result<Option<Advertisement>, AdvertisementsError> {
        let query = match placement {
            Some(placement) => self.in_placement(placement).await?,
            None => self.active(),
        };
        Ok(query.order_by(laravel::db::random()).first().await?)
    }

    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError> {
        let renderer: Arc<dyn CreativeRenderer> =
            match package_toolkit_for_rust_laravel::app::resolve::<dyn CreativeRenderer>().await {
                Ok(bound) => Arc::from(bound),
                Err(_) => Arc::new(CreativeResolver),
            };
        renderer.render(advertisement, placement, attributes).await
    }

    async fn attach_placements_to(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        AttachPlacements::new().execute(advertisement, placements).await
    }

    async fn detach_placements_from(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        DetachPlacements::new().execute(advertisement, placements).await
    }

    async fn sync_placements_of(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        SyncPlacements::new().execute(advertisement, placements).await
    }

    async fn track_impression(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        RecordImpression::new().execute(advertisement, placement, data).await
    }

    async fn track_click(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        RecordClick::new().execute(advertisement, placement, data).await
    }
}
