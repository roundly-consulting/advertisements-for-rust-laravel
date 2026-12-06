//! Buffered tracking (`ADVERTISEMENTS_TRACKING_BUFFERED`).

use laravel::queue::{Queueable, job};

use crate::actions::record_advertisement_event::RecordAdvertisementEvent;
use crate::data::{ImpressionData, PlacementRef};
use crate::enums::AdvertisementEventType;
use crate::models::Advertisement;

/// Records one impression or click on a worker (the PHP `RecordAdvertisementEventJob`). It carries
/// the ad's id, the resolved placement id and the viewer data, never request state; an ad
/// trashed or deleted by then records nothing (PHP's soft-delete scoped `find` gives null).
#[derive(Debug, Clone, Queueable)]
pub struct RecordAdvertisementEventJob {
    /// The advertisement.
    pub advertisement_id: i64,
    /// Impression or click.
    #[serde(rename = "type")]
    pub kind: AdvertisementEventType,
    /// The placement id, resolved at dispatch.
    pub placement: Option<i64>,
    /// The viewer data.
    pub data: Option<ImpressionData>,
}

#[job]
impl RecordAdvertisementEventJob {
    async fn handle(self) -> laravel::Result<()> {
        // An ad trashed (or deleted) since the dispatch records nothing, as PHP's soft-delete
        // scoped `find` gives null.
        let kept = Advertisement::query()
            .filter(Advertisement::id.eq(self.advertisement_id) & Advertisement::kept())
            .exists()
            .await?;
        if !kept {
            return Ok(());
        }
        let placement = self.placement.map(PlacementRef::Id);
        RecordAdvertisementEvent
            .execute(self.advertisement_id, self.kind, placement.as_ref(), self.data)
            .await
            .map_err(crate::error::framework)?;
        Ok(())
    }
}
