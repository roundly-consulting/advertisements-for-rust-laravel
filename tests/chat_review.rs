//! Regressions from the claude.ai chat review (2026-12-15).

mod common;

use advertisements_for_rust_laravel::{Advertisement, AdvertisementData, Placement, PlacementRef, advertisements};
use laravel::testing::prelude::*;

fn kept(ad: &Advertisement) -> impl Future<Output = laravel::Result<Vec<i64>>> {
    let ad = ad.clone();
    async move { Ok(ad.placements().await?.iter().map(|placement| placement.id).collect()) }
}

#[laravel::test(app = common::create)]
async fn f1_a_failed_placement_change_changes_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let a = Placement::factory().create().await?;
    let b = Placement::factory().create().await?;
    api.for_ad(&ad).placements().attach(&[(&a).into()]).await?;

    let synced = api
        .for_ad(&ad)
        .placements()
        .sync(&[(&b).into(), PlacementRef::Id(999_999)])
        .await;
    assert!(synced.is_err(), "an id that names no placement fails its foreign key");
    assert_eq!(
        kept(&ad).await?,
        vec![a.id],
        "the failed sync detached and attached nothing"
    );

    let attached = api
        .for_ad(&ad)
        .placements()
        .attach(&[(&b).into(), PlacementRef::Id(999_999)])
        .await;
    assert!(attached.is_err());
    assert_eq!(kept(&ad).await?, vec![a.id], "the failed attach left no row behind");
    Ok(())
}
