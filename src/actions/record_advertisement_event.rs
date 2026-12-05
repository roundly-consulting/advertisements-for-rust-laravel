use laravel::model::{create, update};

use super::transaction;
use crate::config::AdvertisementsConfig;
use crate::data::{ImpressionData, Meta, PlacementRef};
use crate::enums::AdvertisementEventType;
use crate::error::AdvertisementsError;
use crate::events::{ClickRecorded, ImpressionRecorded};
use crate::jobs::RecordAdvertisementEventJob;
use crate::models::{Advertisement, AdvertisementEvent, now};
use crate::support::location::LocationResolver;
use crate::support::resolvers;
use crate::targeting::php_float;

/// Inline or buffered, as `ADVERTISEMENTS_TRACKING_BUFFERED` says (the PHP `EventRecorder`).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EventRecorder;

impl EventRecorder {
    pub(crate) async fn record(
        &self,
        advertisement: &Advertisement,
        kind: AdvertisementEventType,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        let config = AdvertisementsConfig::current();
        if !config.tracking_buffered {
            return RecordAdvertisementEvent
                .execute(advertisement.id, kind, placement, data)
                .await
                .map(Some);
        }
        let placement = match placement {
            Some(placement) => resolvers::placement_key(placement).await?,
            None => None,
        };
        let job = RecordAdvertisementEventJob {
            advertisement_id: advertisement.id,
            kind,
            placement,
            data,
        };
        let mut dispatch = job.dispatch();
        if let Some(connection) = config.tracking_connection() {
            dispatch = dispatch.on_connection(connection);
        }
        if let Some(queue) = config.tracking_queue() {
            dispatch = dispatch.on_queue(queue);
        }
        dispatch.await?;
        Ok(None)
    }
}

/// Writes one tracking row (the PHP `RecordAdvertisementEvent`): the placement resolved, the
/// moment (default: now), the meta (context, then custom), and with geo stamping the viewer's
/// country and location. The row and the counter's atomic increment commit together, so a failed
/// increment leaves no row for a retried job to double; [`ImpressionRecorded`] or
/// [`ClickRecorded`] follows.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RecordAdvertisementEvent;

impl RecordAdvertisementEvent {
    pub(crate) async fn execute(
        &self,
        advertisement_id: i64,
        kind: AdvertisementEventType,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<AdvertisementEvent, AdvertisementsError> {
        let config = AdvertisementsConfig::current();
        let placement_id = match placement {
            Some(placement) => resolvers::placement_key(placement).await?,
            None => None,
        };
        let occurred_at = data.as_ref().and_then(|data| data.occurred_at).unwrap_or_else(now);
        let mut meta = data.as_ref().map_or_default(ImpressionData::to_meta);
        let ip = data.as_ref().and_then(|data| data.ip.clone()).unwrap_or_default();
        let location = if config.stamp_events && !ip.is_empty() {
            LocationResolver::default().locate(&ip).await
        } else {
            None
        };
        let mut country_code = None;
        // Only a resolved country is stamped: an unresolvable IP, or a rough match without a
        // country, stamps nothing.
        if let Some(location) = location.filter(|location| !location.country_iso_code.is_empty()) {
            country_code = Some(location.country_iso_code.clone());
            if !location.region.is_empty() {
                meta.insert("region", location.region.clone());
            }
            if !location.city.is_empty() {
                meta.insert("city", location.city.clone());
            }
            meta.insert("latitude", php_float(location.latitude));
            meta.insert("longitude", php_float(location.longitude));
        }
        let meta: Option<Meta> = Some(meta);
        let event = transaction(async || {
            let event = create!(AdvertisementEvent {
                advertisement_id,
                placement_id,
                country_code: country_code.clone(),
                r#type: kind,
                occurred_at,
                meta: meta.clone(),
            })
            .await?;
            let counter = Advertisement::query().filter(Advertisement::id.eq(advertisement_id));
            match kind {
                AdvertisementEventType::Impression => update!(counter { impressions_count += 1 }).await?,
                AdvertisementEventType::Click => update!(counter { clicks_count += 1 }).await?,
            };
            Ok(event)
        })
        .await?;
        // The row and the counter are committed: a failing listener is reported, never returned,
        // or the buffered job's retry would record the impression (or click) twice.
        let dispatched = match kind {
            AdvertisementEventType::Impression => ImpressionRecorded { event: event.clone() }.dispatch().await,
            AdvertisementEventType::Click => ClickRecorded { event: event.clone() }.dispatch().await,
        };
        if let Err(error) = dispatched {
            laravel::report(error);
        }
        Ok(event)
    }
}
