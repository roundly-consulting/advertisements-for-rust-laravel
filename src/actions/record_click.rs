use super::record_advertisement_event::EventRecorder;
use crate::data::{ImpressionData, PlacementRef};
use crate::enums::AdvertisementEventType;
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementEvent};

/// Records a click: inline (the row and the counter in one transaction, the event after),
/// or, with `ADVERTISEMENTS_TRACKING_BUFFERED`, as a queued job (then none is returned).
#[derive(Debug, Clone, Copy, Default)]
pub struct RecordClick;

impl RecordClick {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Records a click of `advertisement` in `placement`.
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
            .record(advertisement, AdvertisementEventType::Click, placement, data)
            .await
    }
}
