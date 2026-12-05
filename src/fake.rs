use std::collections::BTreeMap;
use std::sync::Mutex;

use laravel::db::Builder;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;

use crate::contract::AdvertisementsApi;
use crate::data::{AdvertisementData, ImpressionData, PlacementRef};
use crate::enums::AdvertisementEventType;
use crate::error::AdvertisementsError;
use crate::manager::AdvertisementsManager;
use crate::models::{Advertisement, AdvertisementEvent};
use crate::targeting::Viewer;

/// One tracking call the fake recorded (the PHP `RecordedEvent`).
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedEvent {
    /// The ad.
    pub advertisement: Advertisement,
    /// Impression or click.
    pub kind: AdvertisementEventType,
    /// The placement, as given.
    pub placement: Option<PlacementRef>,
    /// The viewer data, as given.
    pub data: Option<ImpressionData>,
}

/// One placement change the fake recorded (the PHP `RecordedPlacements`).
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedPlacements {
    /// The ad.
    pub advertisement: Advertisement,
    /// The placements, as given.
    pub placements: Vec<PlacementRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Form {
    Id(i64),
    Key(String),
}

fn forms(placement: &PlacementRef) -> Vec<Form> {
    match placement {
        PlacementRef::Model { id, slug } => vec![Form::Id(*id), Form::Key(slug.clone())],
        PlacementRef::Id(id) => vec![Form::Id(*id)],
        PlacementRef::Key(key) => vec![Form::Key(key.clone())],
    }
}

impl RecordedPlacements {
    /// Whether the change named `placement`: a loaded placement matches its id or its slug; an id
    /// and a key match only their own kind (as PHP's strict comparison).
    #[must_use]
    pub fn includes(&self, placement: &PlacementRef) -> bool {
        let wanted = forms(placement);
        self.placements
            .iter()
            .flat_map(forms)
            .any(|form| wanted.contains(&form))
    }
}

/// The recording stand-in for the package's API (the PHP `Advertisements::fake()`).
///
/// Lifecycle calls (create, update, publish, unpublish, expire, archive, delete) and placement
/// changes still run against the database through the manager, so reads and events behave
/// normally; each is recorded too. Tracking is recorded in memory only: no row, no counter, no
/// job, and none returned, as buffered tracking does. The handle's live-ad and placement checks
/// still apply.
///
/// ```ignore
/// let fake = Arc::new(AdvertisementsFake::default());
/// app.swap_as(fake.clone() as Arc<dyn AdvertisementsApi>);
/// // … run the code under test …
/// fake.assert_published(|ad| ad.id == advertisement.id);
/// ```
#[derive(Debug, Default)]
pub struct AdvertisementsFake {
    manager: AdvertisementsManager,
    lifecycle: Mutex<BTreeMap<&'static str, Vec<Advertisement>>>,
    placement_changes: Mutex<BTreeMap<&'static str, Vec<RecordedPlacements>>>,
    tracked: Mutex<Vec<RecordedEvent>>,
}

macro_rules! lifecycle_asserts {
    ($verb:literal, $assert:ident, $nothing:ident) => {
        #[doc = concat!("Asserts that an ad was ", $verb, " matching `matches`.")]
        ///
        /// # Panics
        ///
        /// When none was.
        #[track_caller]
        pub fn $assert(&self, matches: impl Fn(&Advertisement) -> bool) {
            let recorded = self.lifecycle_of($verb);
            assert!(
                recorded.iter().any(|ad| matches(ad)),
                concat!(
                    "Expected an advertisement to be ",
                    $verb,
                    " matching the given criteria, but none was."
                )
            );
        }

        #[doc = concat!("Asserts that no ad was ", $verb, ".")]
        ///
        /// # Panics
        ///
        /// When one was.
        #[track_caller]
        pub fn $nothing(&self) {
            let recorded = self.lifecycle_of($verb);
            assert!(
                recorded.is_empty(),
                concat!("Expected no advertisement to be ", $verb, ", but {} were."),
                recorded.len()
            );
        }
    };
}

macro_rules! placement_asserts {
    ($verb:literal, $assert:ident, $nothing:ident) => {
        #[doc = concat!("Asserts that placements were ", $verb, " matching `matches`.")]
        ///
        /// # Panics
        ///
        /// When none were.
        #[track_caller]
        pub fn $assert(&self, matches: impl Fn(&RecordedPlacements) -> bool) {
            let recorded = self.placement_changes_of($verb);
            assert!(
                recorded.iter().any(|change| matches(change)),
                concat!(
                    "Expected placements to be ",
                    $verb,
                    " matching the given criteria, but none were."
                )
            );
        }

        #[doc = concat!("Asserts that no placements were ", $verb, ".")]
        ///
        /// # Panics
        ///
        /// When some were.
        #[track_caller]
        pub fn $nothing(&self) {
            let recorded = self.placement_changes_of($verb);
            assert!(
                recorded.is_empty(),
                concat!("Expected no placements to be ", $verb, ", but {} changes were."),
                recorded.len()
            );
        }
    };
}

impl AdvertisementsFake {
    fn lifecycle_of(&self, verb: &str) -> Vec<Advertisement> {
        self.lifecycle
            .lock()
            .map_or_default(|recorded| recorded.get(verb).cloned().unwrap_or_default())
    }

    fn placement_changes_of(&self, verb: &str) -> Vec<RecordedPlacements> {
        self.placement_changes
            .lock()
            .map_or_default(|recorded| recorded.get(verb).cloned().unwrap_or_default())
    }

    fn record(&self, verb: &'static str, advertisement: &Advertisement) {
        if let Ok(mut recorded) = self.lifecycle.lock() {
            recorded.entry(verb).or_default().push(advertisement.clone());
        }
    }

    fn record_placements(&self, verb: &'static str, advertisement: &Advertisement, placements: &[PlacementRef]) {
        if let Ok(mut recorded) = self.placement_changes.lock() {
            recorded.entry(verb).or_default().push(RecordedPlacements {
                advertisement: advertisement.clone(),
                placements: placements.to_vec(),
            });
        }
    }

    fn track(
        &self,
        advertisement: &Advertisement,
        kind: AdvertisementEventType,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) {
        if let Ok(mut tracked) = self.tracked.lock() {
            tracked.push(RecordedEvent {
                advertisement: advertisement.clone(),
                kind,
                placement: placement.cloned(),
                data,
            });
        }
    }

    /// Every tracking call recorded so far.
    pub fn tracked(&self) -> Vec<RecordedEvent> {
        self.tracked.lock().map_or_default(|tracked| tracked.clone())
    }

    lifecycle_asserts!("created", assert_created, assert_nothing_created);
    lifecycle_asserts!("updated", assert_updated, assert_nothing_updated);
    lifecycle_asserts!("published", assert_published, assert_nothing_published);
    lifecycle_asserts!("unpublished", assert_unpublished, assert_nothing_unpublished);
    lifecycle_asserts!("expired", assert_expired, assert_nothing_expired);
    lifecycle_asserts!("archived", assert_archived, assert_nothing_archived);
    lifecycle_asserts!("deleted", assert_deleted, assert_nothing_deleted);
    placement_asserts!("attached", assert_placements_attached, assert_nothing_attached);
    placement_asserts!("detached", assert_placements_detached, assert_nothing_detached);
    placement_asserts!("synced", assert_placements_synced, assert_nothing_synced);

    /// Asserts that an impression was recorded matching `matches`.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_impression_recorded(&self, matches: impl Fn(&RecordedEvent) -> bool) {
        self.assert_tracked(AdvertisementEventType::Impression, matches);
    }

    /// Asserts that a click was recorded matching `matches`.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_click_recorded(&self, matches: impl Fn(&RecordedEvent) -> bool) {
        self.assert_tracked(AdvertisementEventType::Click, matches);
    }

    /// Asserts that no impression and no click was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_recorded(&self) {
        let tracked = self.tracked();
        assert!(
            tracked.is_empty(),
            "Expected no tracking events to be recorded, but {} were.",
            tracked.len()
        );
    }

    #[track_caller]
    fn assert_tracked(&self, kind: AdvertisementEventType, matches: impl Fn(&RecordedEvent) -> bool) {
        let found = self.tracked().iter().any(|event| event.kind == kind && matches(event));
        assert!(
            found,
            "Expected a [{kind}] to be recorded matching the given criteria, but none was."
        );
    }
}

#[async_trait]
impl AdvertisementsApi for AdvertisementsFake {
    async fn create(&self, data: AdvertisementData) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.create(data).await?;
        self.record("created", &advertisement);
        Ok(advertisement)
    }

    async fn update(
        &self,
        advertisement: &Advertisement,
        data: AdvertisementData,
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.update(advertisement, data).await?;
        self.record("updated", &advertisement);
        Ok(advertisement)
    }

    async fn publish(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.publish(advertisement, at).await?;
        self.record("published", &advertisement);
        Ok(advertisement)
    }

    async fn unpublish(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.unpublish(advertisement).await?;
        self.record("unpublished", &advertisement);
        Ok(advertisement)
    }

    async fn expire(
        &self,
        advertisement: &Advertisement,
        at: Option<Timestamp>,
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.expire(advertisement, at).await?;
        self.record("expired", &advertisement);
        Ok(advertisement)
    }

    async fn archive(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.archive(advertisement).await?;
        self.record("archived", &advertisement);
        Ok(advertisement)
    }

    async fn delete(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.delete(advertisement).await?;
        self.record("deleted", &advertisement);
        Ok(advertisement)
    }

    async fn restore(&self, advertisement: &Advertisement) -> Result<Advertisement, AdvertisementsError> {
        self.manager.restore(advertisement).await
    }

    async fn force_delete(&self, advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
        self.manager.force_delete(advertisement).await
    }

    async fn prune(&self, chunk: u64) -> Result<u64, AdvertisementsError> {
        self.manager.prune(chunk).await
    }

    async fn in_placement(&self, placement: &PlacementRef) -> Result<Builder<Advertisement>, AdvertisementsError> {
        self.manager.in_placement(placement).await
    }

    async fn targeted_in(
        &self,
        placement: &PlacementRef,
        viewer: Option<Viewer>,
    ) -> Result<Builder<Advertisement>, AdvertisementsError> {
        self.manager.targeted_in(placement, viewer).await
    }

    async fn random(&self, placement: Option<&PlacementRef>) -> Result<Option<Advertisement>, AdvertisementsError> {
        self.manager.random(placement).await
    }

    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError> {
        self.manager.render(advertisement, placement, attributes).await
    }

    async fn attach_placements_to(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.attach_placements_to(advertisement, placements).await?;
        self.record_placements("attached", &advertisement, placements);
        Ok(advertisement)
    }

    async fn detach_placements_from(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.detach_placements_from(advertisement, placements).await?;
        self.record_placements("detached", &advertisement, placements);
        Ok(advertisement)
    }

    async fn sync_placements_of(
        &self,
        advertisement: &Advertisement,
        placements: &[PlacementRef],
    ) -> Result<Advertisement, AdvertisementsError> {
        let advertisement = self.manager.sync_placements_of(advertisement, placements).await?;
        self.record_placements("synced", &advertisement, placements);
        Ok(advertisement)
    }

    async fn track_impression(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        self.track(advertisement, AdvertisementEventType::Impression, placement, data);
        Ok(None)
    }

    async fn track_click(
        &self,
        advertisement: &Advertisement,
        placement: Option<&PlacementRef>,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        self.track(advertisement, AdvertisementEventType::Click, placement, data);
        Ok(None)
    }
}
