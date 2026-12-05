//! The recording fake: lifecycle and placement calls still run and are recorded, tracking is
//! recorded only, and every assertion fails loudly.

mod common;

use std::sync::Arc;

use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementEvent, AdvertisementEventType, AdvertisementsApi,
    AdvertisementsFake, ImpressionData, Placement, PlacementRef, RecordedPlacements, advertisements,
};
use laravel::testing::prelude::*;

fn install(app: &Application) -> Arc<AdvertisementsFake> {
    let fake = Arc::new(AdvertisementsFake::default());
    app.swap_as(Arc::clone(&fake) as Arc<dyn AdvertisementsApi>);
    fake
}

#[laravel::test(app = common::create)]
async fn the_fake_records_every_call(app: Application) -> laravel::Result<()> {
    let fake = install(&app);
    fake.assert_nothing_created();
    fake.assert_nothing_recorded();
    fake.assert_nothing_attached();

    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let ad = api.update(&ad, AdvertisementData::new("Big Sale")).await?;
    let ad = ad.publish(None).await?;
    let ad = api
        .expire(
            &ad,
            Some(laravel::now().timestamp() + laravel::time::SignedDuration::from_hours(24)),
        )
        .await?;
    let ad = api.unpublish(&ad).await?;
    let ad = ad.archive().await?;
    let placement = Placement::factory().create().await?;
    api.for_ad(&ad).placements().attach(&[(&placement).into()]).await?;
    api.for_ad(&ad).placements().sync(&[placement.id.into()]).await?;
    api.for_ad(&ad).placements().detach(&["nowhere".into()]).await?;
    let ad = ad.trash().await?;
    let ad = api.restore(&ad).await?;

    fake.assert_created(|created| created.id == ad.id);
    fake.assert_updated(|updated| updated.localized_name().as_deref() == Some("Big Sale"));
    fake.assert_published(|published| published.id == ad.id);
    fake.assert_expired(|expired| expired.expires_at.is_some());
    fake.assert_unpublished(|draft| draft.published_at.is_none());
    fake.assert_archived(Advertisement::is_archived);
    fake.assert_deleted(Advertisement::trashed);
    fake.assert_placements_attached(|change| change.includes(&placement.slug.as_str().into()));
    fake.assert_placements_synced(|change| change.includes(&(&placement).into()));
    fake.assert_placements_detached(|change| !change.includes(&placement.id.into()));
    assert_eq!(Advertisement::query().count().await?, 1, "lifecycle calls still run");

    let ad = api.publish(&ad, None).await?;
    let tracker = api.for_ad(&ad).track(Some((&placement).into())).await?;
    assert!(
        tracker
            .impression(Some(ImpressionData::new().ip("1.2.3.4")))
            .await?
            .is_none()
    );
    assert!(tracker.click(None).await?.is_none());
    assert_eq!(
        AdvertisementEvent::query().count().await?,
        0,
        "tracking is recorded only"
    );
    fake.assert_impression_recorded(|event| {
        event.advertisement.id == ad.id && event.data.as_ref().and_then(|data| data.ip.as_deref()) == Some("1.2.3.4")
    });
    fake.assert_click_recorded(|event| event.placement == Some(PlacementRef::from(&placement)));
    assert_eq!(fake.tracked().len(), 2);
    assert_eq!(fake.tracked()[1].kind, AdvertisementEventType::Click);

    // Reads go through to the manager.
    assert_eq!(api.in_placement(&(&placement).into()).await?.count().await?, 1);
    assert!(api.random(None).await?.is_some());
    let served = api.targeted_in(&(&placement).into(), None).await?.count().await?;
    assert_eq!(served, 1);
    assert!(
        api.render(&ad, &(&placement).into(), &[])
            .await?
            .contains("advertisement-text-ad")
    );
    api.force_delete(&ad).await?;
    assert_eq!(api.prune(10).await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_placement_change_matches_by_kind(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let change = RecordedPlacements {
        advertisement: Advertisement::factory().create().await?,
        placements: vec![
            PlacementRef::Model {
                id: 3,
                slug: "top".to_owned(),
            },
            PlacementRef::Id(7),
        ],
    };
    assert!(change.includes(&PlacementRef::Id(3)));
    assert!(change.includes(&"top".into()));
    assert!(change.includes(&PlacementRef::Model {
        id: 7,
        slug: "x".to_owned()
    }));
    assert!(!change.includes(&"7".into()), "an id never matches a key string");
    Ok(())
}

macro_rules! fails {
    ($name:ident, $call:expr, $message:literal) => {
        #[test]
        #[should_panic(expected = $message)]
        fn $name() {
            let fake = AdvertisementsFake::default();
            $call(&fake);
        }
    };
}

fails!(
    no_create_recorded,
    |fake: &AdvertisementsFake| fake.assert_created(|_| true),
    "Expected an advertisement to be created"
);
fails!(
    no_click_recorded,
    |fake: &AdvertisementsFake| fake.assert_click_recorded(|_| true),
    "Expected a [click] to be recorded"
);
fails!(
    no_impression_recorded,
    |fake: &AdvertisementsFake| fake.assert_impression_recorded(|_| true),
    "Expected a [impression] to be recorded"
);
fails!(
    no_attach_recorded,
    |fake: &AdvertisementsFake| fake.assert_placements_attached(|_| true),
    "Expected placements to be attached"
);

#[laravel::test(app = common::create)]
async fn the_nothing_assertions_fail_after_a_call(app: Application) -> laravel::Result<()> {
    let fake = install(&app);
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let ad = api.publish(&ad, None).await?;
    api.track_impression(&ad, None, None).await?;
    let placement = Placement::factory().create().await?;
    api.attach_placements_to(&ad, &[(&placement).into()]).await?;
    let created = std::panic::catch_unwind(|| fake.assert_nothing_created());
    assert!(created.is_err());
    let recorded = std::panic::catch_unwind(|| fake.assert_nothing_recorded());
    assert!(recorded.is_err());
    let attached = std::panic::catch_unwind(|| fake.assert_nothing_attached());
    assert!(attached.is_err());
    fake.assert_nothing_deleted();
    fake.assert_nothing_synced();
    fake.assert_nothing_detached();
    fake.assert_nothing_updated();
    fake.assert_nothing_expired();
    fake.assert_nothing_archived();
    fake.assert_nothing_unpublished();
    Ok(())
}
