//! Regressions from the claude.ai chat review (2026-12-15).

mod common;

use advertisements_for_rust_laravel::events::AdvertisementDeleted;
use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementsConfig, Category, Placement, PlacementRef, Translations,
    advertisements,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{SignedDuration, Timestamp};

fn now() -> Timestamp {
    laravel::now().timestamp()
}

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

fn blank_fallback() -> Application {
    common::create_with(&[("ADVERTISEMENTS_FALLBACK_LOCALE", ""), ("APP_FALLBACK_LOCALE", "sk")])
}

#[laravel::test(app = blank_fallback)]
async fn f2_a_blank_fallback_locale_turns_the_fallback_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let config = AdvertisementsConfig::current();
    assert_eq!(config.optional_fallback_locale(), None);
    assert_eq!(config.fallback_locale(), "en", "slugs use en");
    let mut ad = Advertisement::factory().create().await?;
    ad.name = Translations::single("de", "Angebot").with("sk", "Zlava");
    assert_eq!(ad.name_in("fr").as_deref(), Some("Angebot"), "the lowest-sorted locale");
    Ok(())
}

fn unset_fallback() -> Application {
    common::create_with(&[("APP_FALLBACK_LOCALE", "sk")])
}

#[laravel::test(app = unset_fallback)]
async fn f2_an_unset_fallback_locale_is_the_applications(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert_eq!(
        AdvertisementsConfig::current().optional_fallback_locale().as_deref(),
        Some("sk")
    );
    let mut ad = Advertisement::factory().create().await?;
    ad.name = Translations::single("de", "Angebot").with("sk", "Zlava");
    assert_eq!(ad.name_in("fr").as_deref(), Some("Zlava"));
    Ok(())
}

fn trashed_slugs_free() -> Application {
    common::create_with(&[("SLUGGABLE_INCLUDE_TRASHED", "false")])
}

#[laravel::test(app = trashed_slugs_free)]
async fn f3_category_and_placement_slugs_stay_reserved_by_trashed_rows(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut shoes = create!(Category {
        name: Translations::single("en", "Shoes"),
    })
    .await?;
    shoes.trash().await?;
    let again = create!(Category {
        name: Translations::single("en", "Shoes"),
    })
    .await?;
    assert_ne!(again.slug, shoes.slug, "the unique index covers trashed rows");

    let mut top = create!(Placement {
        name: Translations::single("en", "Top"),
    })
    .await?;
    top.trash().await?;
    let again = create!(Placement {
        name: Translations::single("en", "Top"),
    })
    .await?;
    assert_ne!(again.slug, top.slug);
    Ok(())
}

fn failing_listener() -> Application {
    common::configure()
        .with_events(|events, _config| {
            events.listen(async |_e: laravel::event::Event<AdvertisementDeleted>| {
                Err::<(), laravel::Error>(laravel::Error::msg("listener failed"))
            });
        })
        .create()
}

#[laravel::test(app = failing_listener)]
async fn f4_prune_counts_an_ad_whose_row_went_even_when_a_listener_fails(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let api = advertisements().await?;
    api.create(AdvertisementData::new("Old").expires_at(now() - SignedDuration::from_hours(1)))
        .await?;
    assert_eq!(api.prune(10).await?, 1);
    assert_eq!(Advertisement::query().count().await?, 0);

    api.create(AdvertisementData::new("Older").expires_at(now() - SignedDuration::from_hours(1)))
        .await?;
    app.command("advertisements:prune")
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 1 advertisement(s).");

    let ad = api.create(AdvertisementData::new("Kept")).await?;
    assert!(
        api.force_delete(&ad).await.is_err(),
        "force_delete still returns the listener's error"
    );
    Ok(())
}
