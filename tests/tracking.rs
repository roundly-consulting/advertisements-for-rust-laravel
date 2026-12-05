//! Tracking: inline rows and atomic counters (also under concurrency), buffered jobs, geo stamping,
//! the live-ad and placement checks, and serving by targeting.

mod common;

use advertisements_for_rust_laravel::events::{ClickRecorded, ImpressionRecorded};
use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementEvent, AdvertisementEventType, AdvertisementsError, ImpressionData,
    Meta, Placement, RecordAdvertisementEventJob, Targeting, Viewer, advertisements,
};
use futures_util::future::join_all;
use geolocation_for_rust_laravel::Coordinates;
use laravel::testing::prelude::*;
use laravel::{event, queue};

async fn live_ad() -> laravel::Result<(Advertisement, Placement)> {
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let ad = api.publish(&ad, None).await?;
    let placement = Placement::factory().create().await?;
    api.for_ad(&ad).placements().attach(&[(&placement).into()]).await?;
    Ok((ad, placement))
}

#[laravel::test(app = common::create)]
async fn concurrent_tracking_counts_every_event(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, placement) = live_ad().await?;
    let api = advertisements().await?;
    let tracker = api.for_ad(&ad).track(Some((&placement).into())).await?;
    let results = join_all((0..25).map(|index| {
        let tracker = &tracker;
        async move {
            if index % 5 == 0 {
                tracker.click(None).await
            } else {
                tracker.impression(None).await
            }
        }
    }))
    .await;
    assert!(results.iter().all(Result::is_ok));
    let ad = Advertisement::query().find(ad.id).await?.expect("the ad exists");
    assert_eq!((ad.impressions(), ad.clicks()), (20, 5));
    assert!((ad.ctr() - 0.25).abs() < f64::EPSILON);
    assert_eq!(AdvertisementEvent::query().count().await?, 25);
    assert_eq!(ad.events().await?.len(), 25);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failed_row_leaves_no_count_and_no_event(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let (ad, _) = live_ad().await?;
    let mut ghost = ad.clone();
    ghost.id = ad.id + 1000;
    let api = advertisements().await?;
    assert!(api.track_impression(&ghost, None, None).await.is_err());
    assert_eq!(AdvertisementEvent::query().count().await?, 0);
    events.assert_not_dispatched::<ImpressionRecorded>();
    let fresh = Advertisement::query().find(ad.id).await?.expect("the ad exists");
    assert_eq!(fresh.impressions(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_tracker_refuses_dead_ads_and_foreign_placements(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, _) = live_ad().await?;
    let other = Placement::factory().create().await?;
    let api = advertisements().await?;
    let error = api.for_ad(&ad).track(Some((&other).into())).await.err();
    assert!(matches!(error, Some(AdvertisementsError::NotInPlacement { .. })));
    let draft = api.create(AdvertisementData::new("Draft")).await?;
    let error = api.for_ad(&draft).track(None).await.expect_err("refused");
    assert_eq!(
        error.to_string(),
        format!("Advertisement [{}] is not live (draft).", draft.id)
    );
    assert_eq!(laravel::Error::from(error.clone()).status().as_u16(), 409);
    let missing = api
        .for_ad(&ad)
        .track(Some("nowhere".into()))
        .await
        .expect_err("refused");
    assert_eq!(laravel::Error::from(missing).status().as_u16(), 404);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn geo_stamping_records_the_country_and_location(app: Application) -> laravel::Result<()> {
    let geo = common::fake_geolocation(&app);
    let events = event::fake();
    let (ad, placement) = live_ad().await?;
    let api = advertisements().await?;
    let event = api
        .track_click(
            &ad,
            Some(&placement.slug.as_str().into()),
            Some(
                ImpressionData::new()
                    .ip("1.2.3.4")
                    .meta(Meta::from_pairs([("campaign", "x")])),
            ),
        )
        .await?
        .expect("recorded inline");
    assert_eq!(event.country_code.as_deref(), Some("SK"));
    assert_eq!(event.placement_id, Some(placement.id));
    let meta = event.meta.expect("meta");
    let mut keys: Vec<&str> = meta.0.keys().map(String::as_str).collect();
    let mut expected = vec!["ip", "campaign", "region", "city", "latitude", "longitude"];
    if !common::on_sqlite() {
        // PostgreSQL stores JSON without its key order: compare the set there.
        keys.sort_unstable();
        expected.sort_unstable();
    }
    assert_eq!(keys, expected);
    geo.assert_located("1.2.3.4");
    events.assert_dispatched::<ClickRecorded>();
    assert_eq!(ad.clicks_by_country().await?, vec![("SK".to_owned(), 1)]);
    Ok(())
}

fn create_without_stamping() -> Application {
    common::create_with(&[("ADVERTISEMENTS_GEO_STAMP", "false")])
}

#[laravel::test(app = create_without_stamping)]
async fn stamping_off_never_locates(app: Application) -> laravel::Result<()> {
    let geo = common::fake_geolocation(&app);
    let (ad, _) = live_ad().await?;
    let event = advertisements()
        .await?
        .track_impression(&ad, None, Some(ImpressionData::new().ip("1.2.3.4")))
        .await?
        .expect("recorded inline");
    assert_eq!(event.country_code, None);
    geo.assert_nothing_located();
    Ok(())
}

fn create_without_geolocation() -> Application {
    testing_for_rust_laravel::app::configure(
        common::DIR,
        media_library_for_rust_laravel::MediaLibraryServiceProvider::default().model::<Advertisement>(),
    )
    .with_providers(|providers| {
        providers.add(sluggable_for_rust_laravel::SluggableServiceProvider);
        providers.add(money_for_rust_laravel::MoneyServiceProvider);
        providers.add(advertisements_for_rust_laravel::AdvertisementsServiceProvider);
    })
    .with_envs(common::environment(&[]))
    .with_migrations(common::fixture_migrations())
    .refresh_database()
    .create()
}

#[laravel::test(app = create_without_geolocation)]
async fn a_failed_lookup_is_reported_and_stamps_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // No geolocation provider is registered, so resolving the API fails: reported, not raised.
    let (ad, placement) = live_ad().await?;
    let api = advertisements().await?;
    let event = api
        .track_impression(&ad, None, Some(ImpressionData::new().ip("8.8.8.8")))
        .await?
        .expect("recorded inline");
    assert_eq!(event.country_code, None);
    let served = api
        .targeted_in(&(&placement).into(), Some(Viewer::Ip("8.8.8.8".to_owned())))
        .await?
        .count()
        .await?;
    assert_eq!(served, 1, "an unlocated viewer sees untargeted ads");
    Ok(())
}

fn create_buffered() -> Application {
    common::create_with(&[
        ("ADVERTISEMENTS_TRACKING_BUFFERED", "true"),
        ("ADVERTISEMENTS_TRACKING_QUEUE", "tracking"),
        ("ADVERTISEMENTS_TRACKING_CONNECTION", "redis"),
    ])
}

#[laravel::test(app = create_buffered)]
async fn buffered_tracking_queues_a_job(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, placement) = live_ad().await?;
    let queue = queue::fake();
    let api = advertisements().await?;
    let recorded = api
        .for_ad(&ad)
        .track(Some(placement.slug.as_str().into()))
        .await?
        .impression(Some(ImpressionData::new().ip("1.2.3.4")))
        .await?;
    assert!(recorded.is_none());
    queue.assert_pushed_where::<RecordAdvertisementEventJob>(|job| {
        job.advertisement_id == ad.id
            && job.placement == Some(placement.id)
            && job.kind == AdvertisementEventType::Impression
            && job.queue() == "tracking"
            && job.connection() == "redis"
    });
    assert_eq!(AdvertisementEvent::query().count().await?, 0);
    Ok(())
}

fn create_buffered_sync() -> Application {
    common::create_with(&[("ADVERTISEMENTS_TRACKING_BUFFERED", "true")])
}

#[laravel::test(app = create_buffered_sync)]
async fn the_buffered_job_records_the_event(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, placement) = live_ad().await?;
    let api = advertisements().await?;
    assert!(api.track_click(&ad, Some(&placement.id.into()), None).await?.is_none());
    let fresh = Advertisement::query().find(ad.id).await?.expect("the ad exists");
    assert_eq!(fresh.clicks(), 1);
    // An ad deleted for good before the worker runs is skipped.
    api.force_delete(&fresh).await?;
    assert!(api.track_click(&fresh, None, None).await?.is_none());
    assert_eq!(AdvertisementEvent::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn serving_filters_by_targeting(app: Application) -> laravel::Result<()> {
    let geo = common::fake_geolocation(&app);
    let (mut slovak, placement) = live_ad().await?;
    slovak.set_targeting(Some(Targeting::countries(["SK"]))).await?;
    let api = advertisements().await?;
    let global = api.create(AdvertisementData::new("Everyone")).await?;
    let global = api.publish(&global, None).await?;
    api.for_ad(&global).placements().attach(&[(&placement).into()]).await?;
    let mut nearby = api.create(AdvertisementData::new("Nearby")).await?;
    nearby
        .set_targeting(Some(
            Targeting::default().within(Coordinates::new(52.52, 13.405).expect("valid"), 10.0),
        ))
        .await?;
    assert_eq!(
        nearby.target_latitude.map(|value| value.to_string()).as_deref(),
        Some("52.52")
    );

    let ids = async |viewer: Option<Viewer>| -> laravel::Result<Vec<i64>> {
        api.targeted_in(&(&placement).into(), viewer)
            .await?
            .order_by(Advertisement::id.asc())
            .pluck(Advertisement::id)
            .await
    };
    assert_eq!(
        ids(Some(Viewer::Ip("1.2.3.4".to_owned()))).await?,
        vec![slovak.id, global.id]
    );
    assert_eq!(ids(Some(Viewer::Ip("5.6.7.8".to_owned()))).await?, vec![global.id]);
    assert_eq!(ids(None).await?, vec![global.id]);
    geo.assert_located("1.2.3.4");

    slovak.set_targeting(Some(Targeting::default())).await?;
    assert_eq!(slovak.targeting, None, "empty rules are no targeting");
    Ok(())
}

fn create_untargeted() -> Application {
    common::create_with(&[("ADVERTISEMENTS_GEO_TARGETING", "false")])
}

#[laravel::test(app = create_untargeted)]
async fn targeting_off_serves_every_ad(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (mut ad, placement) = live_ad().await?;
    ad.set_targeting(Some(Targeting::countries(["SK"]))).await?;
    let served = advertisements()
        .await?
        .targeted_in(&(&placement).into(), Some(Viewer::Country("DE".to_owned())))
        .await?
        .count()
        .await?;
    assert_eq!(served, 1);
    Ok(())
}

#[laravel::test(app = create_buffered_sync)]
async fn the_buffered_job_skips_a_trashed_ad(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, _) = live_ad().await?;
    let api = advertisements().await?;
    let trashed = api.delete(&ad).await?;
    assert!(api.track_click(&trashed, None, None).await?.is_none());
    assert_eq!(AdvertisementEvent::query().count().await?, 0);
    let stored: Vec<i64> = Advertisement::query()
        .filter(Advertisement::id.eq(ad.id))
        .pluck(Advertisement::clicks_count)
        .await?;
    assert_eq!(stored, [0]);
    Ok(())
}

/// A host listener on clicks that always fails.
fn create_with_failing_listener() -> Application {
    common::configure_with(&[("ADVERTISEMENTS_TRACKING_BUFFERED", "true")])
        .with_events(|events, _config| {
            events.listen(
                async |_e: laravel::event::Event<advertisements_for_rust_laravel::events::ClickRecorded>| {
                    Err::<(), laravel::Error>(laravel::Error::msg("listener failed"))
                },
            );
        })
        .create()
}

#[laravel::test(app = create_with_failing_listener)]
async fn a_failing_listener_never_fails_a_stored_record(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, _) = live_ad().await?;
    let api = advertisements().await?;
    // The sync queue runs the job at once: its retry would record the click twice.
    assert!(api.track_click(&ad, None, None).await?.is_none());
    assert_eq!(AdvertisementEvent::query().count().await?, 1);
    let stored: Vec<i64> = Advertisement::query()
        .filter(Advertisement::id.eq(ad.id))
        .pluck(Advertisement::clicks_count)
        .await?;
    assert_eq!(stored, [1]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn tracking_rows_reach_kept_ads_and_placements_only(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ad, mut placement) = live_ad().await?;
    let api = advertisements().await?;
    let event = api
        .track_click(&ad, Some(&placement.id.into()), None)
        .await?
        .expect("recorded at once");
    assert_eq!(event.placement().await?.map(|found| found.id), Some(placement.id));
    assert_eq!(event.tracked().await?.map(|found| found.id), Some(ad.id));
    placement.trash().await?;
    api.delete(&ad).await?;
    assert!(event.placement().await?.is_none());
    assert!(event.tracked().await?.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_targeting_pre_pass_reads_two_columns(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (mut ad, placement) = live_ad().await?;
    ad.set_targeting(Some(Targeting::countries(["SK"]))).await?;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = std::sync::Arc::clone(&seen);
    laravel::db::listen(move |query| {
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(query.sql.clone());
    });
    let served = advertisements()
        .await?
        .targeted_in(&(&placement).into(), Some(Viewer::Country("SK".to_owned())))
        .await?
        .count()
        .await?;
    assert_eq!(served, 1);
    let statements = seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    // Unquoted, so the check reads the same on every driver.
    let pre_pass: Vec<String> = statements
        .iter()
        .map(|sql| sql.replace(['"', '`'], ""))
        .filter(|sql| sql.contains("targeting is not null"))
        .collect();
    assert_ne!(pre_pass.len(), 0, "the pre-pass ran");
    for sql in &pre_pass {
        assert!(
            sql.starts_with("select id from") || sql.starts_with("select advertisements.id from"),
            "{sql}"
        );
    }
    Ok(())
}
