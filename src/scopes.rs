//! The PHP twin's query scopes that need a lookup first (`forPlacement`, `inCategory`,
//! `targetedAt`), as methods on an advertisement query. The plain ones are conditions on the
//! model ([`Advertisement::published`], [`Advertisement::active`], …).

use std::future::Future;

use laravel::db::{Builder, Condition};

use crate::config::AdvertisementsConfig;
use crate::data::{CategoryRef, PlacementRef};
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, AdvertisementPlacement, Category, Placement};
use crate::support::resolvers;
use crate::targeting::{Targeting, TargetingPolicy, Viewer};

fn nothing() -> Condition {
    laravel::db::any(Vec::<Condition>::new())
}

/// Scopes on an advertisement query.
pub trait AdvertisementQuery: Sized {
    /// Ads running in the (kept) placement; an unknown placement matches none.
    fn for_placement(self, placement: &PlacementRef) -> impl Future<Output = Result<Self, AdvertisementsError>> + Send;

    /// Ads in the category, or with `include_descendants` in it or any category below it; an
    /// unknown category matches none (not the uncategorised ads).
    fn in_category(
        self,
        category: &CategoryRef,
        include_descendants: bool,
    ) -> impl Future<Output = Result<Self, AdvertisementsError>> + Send;

    /// Ads targeting lets `viewer` see (the PHP `targetedAt`): for a viewer targeting can't place,
    /// untargeted ads only (or every ad with `match_when_unknown = all`); otherwise the targeted
    /// ads whose rules match, plus the untargeted ones with `untargeted_match`. An IP viewer is
    /// treated as unplaced: locate it first (the API's `targeted_in` does).
    fn targeted_at(self, viewer: Option<&Viewer>) -> impl Future<Output = Result<Self, AdvertisementsError>> + Send;

    /// [`targeted_at`](Self::targeted_at) under an explicit `policy` instead of the settings.
    fn targeted_at_with(
        self,
        viewer: Option<&Viewer>,
        policy: TargetingPolicy,
    ) -> impl Future<Output = Result<Self, AdvertisementsError>> + Send;
}

impl AdvertisementQuery for Builder<Advertisement> {
    async fn for_placement(self, placement: &PlacementRef) -> Result<Self, AdvertisementsError> {
        let Some(key) = resolvers::placement_key(placement).await? else {
            return Ok(self.filter(nothing()));
        };
        let kept = Placement::query()
            .filter(Placement::id.eq(key) & Placement::kept())
            .select_column(Placement::id);
        let ads = AdvertisementPlacement::query()
            .filter(AdvertisementPlacement::placement_id.is_in(kept))
            .select_column(AdvertisementPlacement::advertisement_id);
        Ok(self.filter(Advertisement::id.is_in(ads)))
    }

    async fn in_category(self, category: &CategoryRef, include_descendants: bool) -> Result<Self, AdvertisementsError> {
        let Some(key) = resolvers::category_key(category).await? else {
            return Ok(self.filter(nothing()));
        };
        if !include_descendants {
            return Ok(self.filter(Advertisement::category_id.eq(Some(key))));
        }
        let mut ids = vec![key];
        if let Some(root) = Category::query()
            .filter(Category::id.eq(key) & Category::kept())
            .first()
            .await?
        {
            ids.extend(root.descendants().await?.into_iter().map(|category| category.id));
        }
        Ok(self.filter(Advertisement::category_id.is_in(ids.into_iter().map(Some).collect::<Vec<_>>())))
    }

    async fn targeted_at(self, viewer: Option<&Viewer>) -> Result<Self, AdvertisementsError> {
        let policy = TargetingPolicy::from_config(&AdvertisementsConfig::current())?;
        self.targeted_at_with(viewer, policy).await
    }

    async fn targeted_at_with(
        self,
        viewer: Option<&Viewer>,
        policy: TargetingPolicy,
    ) -> Result<Self, AdvertisementsError> {
        let see_all = policy.unknown_matches;
        let Some(viewer) = viewer.filter(|viewer| Targeting::can_place(Some(viewer))) else {
            return Ok(if see_all {
                self
            } else {
                self.filter(Advertisement::targeting.is_null())
            });
        };
        // Only the key and the rules are read (the PHP `get(['id', 'targeting'])`), never the
        // full rows of every targeted ad.
        let targeted: Vec<i64> = self
            .clone()
            .filter(Advertisement::targeting.is_not_null())
            .pluck(Advertisement::id)
            .await?;
        let rows: Vec<TargetedRow> = if targeted.is_empty() {
            Vec::new()
        } else {
            laravel::db::table(<Advertisement as laravel::model::Model>::META.table)
                .select(["id", "targeting"])
                .filter(laravel::db::col("id").is_in(targeted))
                .get()
                .await?
        };
        let matched: Vec<i64> = rows
            .into_iter()
            .filter(|row| {
                row.targeting
                    .as_ref()
                    .is_some_and(|targeting| targeting.matches(viewer, see_all))
            })
            .map(|row| row.id)
            .collect();
        let matched = Advertisement::id.is_in(matched);
        Ok(if policy.untargeted_match {
            self.filter(Advertisement::targeting.is_null() | matched)
        } else {
            self.filter(matched)
        })
    }
}

/// The two columns the targeting pre-pass reads.
#[derive(laravel::db::FromRow)]
struct TargetedRow {
    id: i64,
    targeting: Option<Targeting>,
}
