use super::record_advertisement_event::EventRecorder;
use crate::data::{ImpressionData, PlacementRef};
use crate::enums::AdvertisementEventType;
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementEvent};

/// Records an impression: inline (the row and the counter in one transaction, the event after),
/// or, with `ADVERTISEMENTS_TRACKING_BUFFERED`, as a queued job (then none is returned).
#[derive(Debug, Clone, Copy, Default)]
pub struct RecordImpression;

impl RecordImpression {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Records an impression of `advertisement` in `placement`.
    ///
    /// # Errors
    ///
    /// A database or queue error.
    pub async fn execute(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        EventRecorder
            .record(advertisement, AdvertisementEventType::Impression, placement, data)
            .await
    }
}
