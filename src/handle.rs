//! One advertisement's handle (the PHP `Advertisements::for($ad)`): placements, tracking and the
//! placement check, every call through the API so a fake sees it.

use crate::contract::AdvertisementsApi;
use crate::data::{ImpressionData, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementEvent};
use crate::placements;
use crate::support::resolvers;

impl dyn AdvertisementsApi {
    /// A handle on `advertisement`.
    pub fn for_ad(&self, advertisement: &Advertisement) -> AdvertisementHandle<'_> {
        AdvertisementHandle::new(self, advertisement.clone())
    }
}

/// A handle on one advertisement.
pub struct AdvertisementHandle<'a> {
    api: &'a dyn AdvertisementsApi,
    advertisement: Advertisement,
}

impl std::fmt::Debug for AdvertisementHandle<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AdvertisementHandle")
            .field("advertisement", &self.advertisement.id)
            .finish_non_exhaustive()
    }
}

impl<'a> AdvertisementHandle<'a> {
    /// A handle on `advertisement` through `api`.
    pub fn new(api: &'a dyn AdvertisementsApi, advertisement: Advertisement) -> Self {
        Self { api, advertisement }
    }

    /// The ad's placements.
    #[must_use]
    pub fn placements(&self) -> AdvertisementPlacements<'a> {
        AdvertisementPlacements {
            api: self.api,
            advertisement: self.advertisement.clone(),
        }
    }

    /// A tracker for the ad in `placement` (none: no placement).
    ///
    /// # Errors
    ///
    /// [`AdvertisementsError::NotActive`] when the ad isn't being served,
    /// [`AdvertisementsError::NotInPlacement`] when it doesn't run in `placement`, or a database
    /// error.
    pub async fn track(
        &self,
        placement: Option<PlacementRef>,
    ) -> Result<AdvertisementTracker<'a>, AdvertisementsError> {
        if !self.advertisement.is_active() {
            return Err(AdvertisementsError::NotActive {
                id: self.advertisement.id,
                status: self.advertisement.effective_status(),
            });
        }
        if let Some(placement) = &placement
            && !self.runs_in(placement).await?
        {
            return Err(AdvertisementsError::NotInPlacement {
                id: self.advertisement.id,
                placement: placement.to_string(),
            });
        }
        Ok(AdvertisementTracker {
            api: self.api,
            advertisement: self.advertisement.clone(),
            placement,
        })
    }

    /// Whether the ad runs in the (kept) `placement`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn runs_in(&self, placement: &PlacementRef) -> Result<bool, AdvertisementsError> {
        match resolvers::placement_key(placement).await? {
            Some(key) => placements::runs_in(self.advertisement.id, key).await,
            None => Ok(false),
        }
    }
}

/// One ad's placements.
pub struct AdvertisementPlacements<'a> {
    api: &'a dyn AdvertisementsApi,
    advertisement: Advertisement,
}

impl std::fmt::Debug for AdvertisementPlacements<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AdvertisementPlacements")
            .field("advertisement", &self.advertisement.id)
            .finish_non_exhaustive()
    }
}

impl AdvertisementPlacements<'_> {
    /// Runs the ad in more placements.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn attach(&self, placements: &[PlacementRef]) -> Result<Advertisement, AdvertisementsError> {
        self.api.attach_placements_to(&self.advertisement, placements).await
    }

    /// Takes the ad out of placements.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn detach(&self, placements: &[PlacementRef]) -> Result<Advertisement, AdvertisementsError> {
        self.api.detach_placements_from(&self.advertisement, placements).await
    }

    /// Runs the ad in exactly these placements.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn sync(&self, placements: &[PlacementRef]) -> Result<Advertisement, AdvertisementsError> {
        self.api.sync_placements_of(&self.advertisement, placements).await
    }
}

/// Tracks one live ad in one placement (checked when the tracker was made).
pub struct AdvertisementTracker<'a> {
    api: &'a dyn AdvertisementsApi,
    advertisement: Advertisement,
    placement: Option<PlacementRef>,
}

impl std::fmt::Debug for AdvertisementTracker<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AdvertisementTracker")
            .field("advertisement", &self.advertisement.id)
            .field("placement", &self.placement)
            .finish_non_exhaustive()
    }
}

impl AdvertisementTracker<'_> {
    /// Records an impression.
    ///
    /// # Errors
    ///
    /// A database or queue error.
    pub async fn impression(
        &self,
        data: Option<ImpressionData>,
    ) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        self.api
            .track_impression(&self.advertisement, self.placement.as_ref(), data)
            .await
    }

    /// Records a click.
    ///
    /// # Errors
    ///
    /// A database or queue error.
    pub async fn click(&self, data: Option<ImpressionData>) -> Result<Option<AdvertisementEvent>, AdvertisementsError> {
        self.api
            .track_click(&self.advertisement, self.placement.as_ref(), data)
            .await
    }
}
