//! The lifecycle: create, update, publish, expire, archive, soft and hard deletes, pruning, the
//! model sugar, categories and placements, and the data builders.

mod common;

use advertisements_for_rust_laravel::events::{
    AdvertisementArchived, AdvertisementCreated, AdvertisementDeleted, AdvertisementExpired, AdvertisementPublished,
    AdvertisementUnpublished, AdvertisementUpdated,
};
use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementEvent, AdvertisementPlacement, AdvertisementQuery,
    AdvertisementStatus, AdvertisementsError, Category, CategoryRef, Meta, Placement, Translations, advertisements,
};
use laravel::event;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{SignedDuration, Timestamp};
use money_for_rust_laravel::Money;
use package_toolkit_for_rust_laravel::locale;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde_json::json;

fn now() -> Timestamp {
    laravel::now().timestamp()
}

fn hours(hours: i64) -> SignedDuration {
    SignedDuration::from_hours(hours)
}

#[laravel::test(app = common::create)]
async fn the_lifecycle_moves_the_status_and_dispatches_events(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let events = event::fake();
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Summer Sale")).await?;
    assert_eq!(ad.status, AdvertisementStatus::Draft);
    assert_eq!(ad.localized_slug().as_deref(), Some("summer-sale"));
    events.assert_dispatched_times::<AdvertisementCreated>(1);

    let ad = api.publish(&ad, Some(now() + hours(1))).await?;
    assert_eq!(ad.status, AdvertisementStatus::Scheduled);
    assert!(ad.is_scheduled() && !ad.is_active());
    let ad = api.publish(&ad, None).await?;
    assert!(ad.is_published() && ad.is_active());
    events.assert_dispatched_times::<AdvertisementPublished>(2);

    let ad = api.expire(&ad, Some(now() + hours(2))).await?;
    assert_eq!(ad.status, AdvertisementStatus::Published);
    app.travel(hours(3));
    assert!(ad.is_expired() && !ad.is_active());
    let ad = api.expire(&ad, None).await?;
    assert_eq!(ad.status, AdvertisementStatus::Expired);
    events.assert_dispatched_times::<AdvertisementExpired>(2);

    let ad = api.unpublish(&ad).await?;
    assert_eq!(ad.published_at, None);
    events.assert_dispatched::<AdvertisementUnpublished>();

    let ad = api.archive(&ad).await?;
    assert!(ad.is_archived());
    let ad = api.publish(&ad, None).await?;
    assert_eq!(
        ad.status,
        AdvertisementStatus::Published,
        "publishing lifts the archive, as in PHP"
    );
    assert_eq!(
        ad.effective_status(),
        AdvertisementStatus::Expired,
        "the past expiry still wins"
    );
    events.assert_dispatched::<AdvertisementArchived>();

    let ad = api.delete(&ad).await?;
    assert!(ad.trashed());
    events.assert_dispatched_where::<AdvertisementDeleted>(|event| event.advertisement.deleted_at.is_some());
    assert_eq!(api.query().count().await?, 0);
    assert_eq!(
        Advertisement::query().count().await?,
        1,
        "the model query stays unscoped"
    );
    let ad = api.restore(&ad).await?;
    assert!(!ad.trashed());
    assert_eq!(api.query().count().await?, 1);
    api.force_delete(&ad).await?;
    assert_eq!(Advertisement::query().count().await?, 0);
    events.assert_dispatched_times::<AdvertisementDeleted>(2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_model_sugar_goes_through_the_api(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let ad = Advertisement::factory().create().await?;
    let ad = ad.publish(None).await?;
    let ad = ad.expire(Some(now() + hours(5))).await?;
    let ad = ad.archive().await?;
    let ad = ad.unpublish().await?;
    let ad = ad.trash().await?;
    assert!(ad.trashed());
    events.assert_dispatched::<AdvertisementPublished>();
    events.assert_dispatched::<AdvertisementExpired>();
    events.assert_dispatched::<AdvertisementArchived>();
    events.assert_dispatched::<AdvertisementUnpublished>();
    events.assert_dispatched::<AdvertisementDeleted>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn updates_write_only_what_is_given(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake();
    let api = advertisements().await?;
    let author = common::user().await?;
    let category = Category::factory().create().await?;
    let ad = api
        .create(
            AdvertisementData::from_minor("Bike", 1500, None)?
                .description("Fast")
                .category(&category)
                .author(common::r(&author))
                .meta(Meta::from_pairs([("source", "web")])),
        )
        .await?;
    assert_eq!(ad.price()?, Some(Money::of_minor(1500, "EUR")?));
    assert_eq!(ad.author(), Some(common::r(&author)));
    assert_eq!(ad.category().await?.map(|found| found.id), Some(category.id));

    locale::set("sk");
    let ad = api.update(&ad, AdvertisementData::new("Bicykel")).await?;
    locale::set("en");
    assert_eq!(ad.name_in("sk").as_deref(), Some("Bicykel"));
    assert_eq!(ad.localized_name().as_deref(), Some("Bike"));
    assert_eq!(ad.localized_description().as_deref(), Some("Fast"));
    assert_eq!(ad.category_id, Some(category.id));
    assert_eq!(
        ad.meta.as_ref().and_then(|meta| meta.get("source")),
        Some(&json!("web"))
    );

    let ad = api
        .update(
            &ad,
            AdvertisementData::from_decimal("Bike", "12.5", Some("USD"))?
                .without_category()
                .without_description()
                .without_author()
                .without_meta()
                .without_published_at()
                .without_expires_at(),
        )
        .await?;
    assert_eq!(ad.price()?, Some(Money::of_minor(1250, "USD")?));
    assert_eq!(
        (ad.category_id, ad.description.clone(), ad.author(), ad.meta.clone()),
        (None, None, None, None)
    );
    let ad = api.update(&ad, AdvertisementData::new("Bike").without_price()).await?;
    assert_eq!(ad.price_minor, None);
    assert_eq!(
        ad.currency.as_deref(),
        Some("USD"),
        "clearing the amount keeps the currency, as PHP"
    );
    events.assert_dispatched_times::<AdvertisementUpdated>(3);

    let unsupported = api
        .create(AdvertisementData::new("Ghost").author(ModelRef::new("user", RefKey::String("abc".into()))))
        .await;
    assert!(matches!(unsupported, Err(AdvertisementsError::UnsupportedKey(_))));
    let digits = api
        .create(AdvertisementData::new("Digits").author(ModelRef::new("user", RefKey::String("7".into()))))
        .await?;
    assert_eq!(digits.author_id, Some(7));
    assert!(AdvertisementData::from_decimal("Bad", "1.234", Some("EUR")).is_err());
    assert!(AdvertisementData::new("x").priced(100, "XXX").is_err());
    let data = AdvertisementData::new("x")
        .priced(100, "EUR")?
        .published_at(now())
        .expires_at(now());
    for field in ["name", "price", "published_at", "expiresAt"] {
        assert!(data.provides(field), "{field}");
    }
    assert!(!data.provides("author") && !data.provides("unknown"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn slugs_are_localized_unique_and_kept_for_trashed_ads(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let first = api.create(AdvertisementData::new("Sale")).await?;
    let trashed = api.create(AdvertisementData::new("Sale")).await?;
    api.delete(&trashed).await?;
    let third = api.create(AdvertisementData::new("Sale")).await?;
    assert_eq!(first.slug.get("en"), Some("sale"));
    assert_eq!(trashed.slug.get("en"), Some("sale-2"));
    assert_eq!(third.slug.get("en"), Some("sale-3"));
    locale::set("sk");
    let first = api.update(&first, AdvertisementData::new("Výpredaj")).await?;
    assert_eq!(first.localized_slug().as_deref(), Some("vypredaj"));
    locale::set("de");
    assert_eq!(first.localized_slug().as_deref(), Some("sale"), "falls back to en");
    locale::set("en");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn categories_and_placements_have_strict_immutable_slugs_and_soft_deletes(
    app: Application,
) -> laravel::Result<()> {
    let _ = &app;
    let parent = create!(Category {
        name: Translations::single("en", "Vehicles"),
    })
    .await?;
    let mut child = create!(Category {
        name: Translations::single("en", "Cars"),
        parent_id: Some(parent.id),
    })
    .await?;
    assert_eq!(parent.slug, "vehicles");
    assert_eq!(parent.localized_name().as_deref(), Some("Vehicles"));
    assert_eq!(child.parent().await?.map(|found| found.id), Some(parent.id));
    assert_eq!(parent.children().await?.len(), 1);
    let taken = create!(Category {
        slug: "vehicles".to_owned(),
        name: Translations::single("en", "Other"),
    })
    .await;
    assert!(taken.is_err(), "a taken slug given by hand is refused");

    child.trash().await?;
    assert!(parent.descendants().await?.is_empty(), "trashed children are left out");
    assert_eq!(Category::query().filter(Category::only_trashed()).count().await?, 1);
    child.restore().await?;
    assert_eq!(parent.descendants().await?.len(), 1);

    let mut placement = create!(Placement {
        name: Translations::single("en", "Sidebar"),
    })
    .await?;
    assert_eq!(placement.localized_name().as_deref(), Some("Sidebar"));
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale").category("vehicles")).await?;
    let ad = api.publish(&ad, None).await?;
    api.for_ad(&ad).placements().attach(&[(&placement).into()]).await?;
    assert_eq!(placement.advertisements().await?.len(), 1);
    assert_eq!(ad.placements().await?.len(), 1);
    assert!(api.for_ad(&ad).runs_in(&"sidebar".into()).await?);
    placement.trash().await?;
    assert!(
        !api.for_ad(&ad).runs_in(&"sidebar".into()).await?,
        "a trashed placement runs nothing"
    );
    assert!(ad.placements().await?.is_empty());
    assert_eq!(api.in_placement(&placement.id.into()).await?.count().await?, 0);
    assert_eq!(Placement::query().filter(Placement::only_trashed()).count().await?, 1);
    placement.restore().await?;
    assert_eq!(api.in_placement(&placement.id.into()).await?.count().await?, 1);
    assert!(api.random(Some(&"sidebar".into())).await?.is_some());
    assert!(api.random(None).await?.is_some());
    assert!(api.random(Some(&"nowhere".into())).await?.is_none());
    assert_eq!(
        api.active()
            .in_category(&CategoryRef::from(&parent), false)
            .await?
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pruning_deletes_expired_ads_for_good(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let api = advertisements().await?;
    let expired = api
        .create(
            AdvertisementData::new("Old")
                .published_at(now() - hours(48))
                .expires_at(now() - hours(1)),
        )
        .await?;
    let trashed = api
        .create(AdvertisementData::new("Older").expires_at(now() - hours(1)))
        .await?;
    api.delete(&trashed).await?;
    let live = api
        .create(AdvertisementData::new("Live").expires_at(now() + hours(1)))
        .await?;
    let placement = Placement::factory().create().await?;
    api.for_ad(&expired).placements().attach(&[(&placement).into()]).await?;
    create!(AdvertisementEvent {
        advertisement_id: expired.id,
        r#type: advertisements_for_rust_laravel::AdvertisementEventType::Impression,
        occurred_at: now(),
    })
    .await?;

    app.command("advertisements:prune --chunk=1")
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 2 advertisement(s).");
    let left: Vec<i64> = Advertisement::query().pluck(Advertisement::id).await?;
    assert_eq!(left, vec![live.id]);
    assert_eq!(AdvertisementPlacement::query().count().await?, 0, "join rows cascade");
    assert_eq!(AdvertisementEvent::query().count().await?, 0, "tracking rows cascade");
    assert_eq!(api.prune(0).await?, 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn factories_build_every_state(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let published = Advertisement::factory().published().create().await?;
    let scheduled = Advertisement::factory().scheduled().create().await?;
    let expired = Advertisement::factory().expired().create().await?;
    let archived = Advertisement::factory().archived().create().await?;
    assert!(published.is_active());
    assert!(scheduled.is_scheduled());
    assert!(expired.is_expired());
    assert!(archived.is_archived());
    assert!(published.price()?.is_some());
    let impression = AdvertisementEvent::factory().impression().create().await?;
    let click = AdvertisementEvent::factory().click().create().await?;
    assert_eq!(impression.r#type.counter_column(), "impressions_count");
    assert_eq!(click.r#type.to_string(), "click");
    assert!(impression.tracked().await?.is_some());
    assert_eq!(
        Category::factory()
            .create()
            .await?
            .localized_name()
            .map(|name| name.is_empty()),
        Some(false)
    );
    let placement = Placement::factory().create().await?;
    assert_ne!(placement.slug, "");
    testing_for_rust_laravel::json::assert_no_class_names(&serde_json::to_value(&published)?);
    Ok(())
}

fn create_with_history() -> Application {
    common::create_with(&[("ADVERTISEMENTS_SLUG_HISTORY", "true")])
}

#[laravel::test(app = create_with_history)]
async fn slug_history_records_a_renamed_ad(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let renamed = api.update(&ad, AdvertisementData::new("Clearance")).await?;
    assert_eq!(renamed.slug.get("en"), Some("clearance"));
    let history = laravel::db::table("slug_history")
        .filter(laravel::db::col("sluggable_id").eq(ad.id))
        .count()
        .await?;
    assert_eq!(history, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_precise_moment_counts_as_the_stored_second(app: Application) -> laravel::Result<()> {
    app.travel_to(
        "2026-09-28T12:00:00.750Z"
            .parse::<Timestamp>()
            .map_err(|error| laravel::Error::msg(error.to_string()))?,
    );
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Now")).await?;
    let published = api.publish(&ad, Some(now())).await?;
    assert_eq!(published.status, AdvertisementStatus::Published);
    assert!(published.is_active());
    let expired = api.expire(&published, Some(now())).await?;
    assert_eq!(expired.status, AdvertisementStatus::Expired);
    Ok(())
}

static UPDATES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Counts the framework's `Updated` events of ads and categories.
fn counting_updates() -> Application {
    common::configure()
        .with_events(|events, _config| {
            events.listen(
                async |_e: laravel::event::Event<laravel::model::Updated<Advertisement>>| {
                    UPDATES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Ok::<(), laravel::Error>(())
                },
            );
            events.listen(async |_e: laravel::event::Event<laravel::model::Updated<Category>>| {
                UPDATES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}

#[laravel::test(app = counting_updates)]
async fn a_trash_is_no_update(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Gone")).await?;
    let mut category = Category::factory().create().await?;
    let before = UPDATES.load(std::sync::atomic::Ordering::SeqCst);
    api.delete(&ad).await?;
    category.trash().await?;
    assert_eq!(UPDATES.load(std::sync::atomic::Ordering::SeqCst), before);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_category_lists_its_kept_ads(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let category = Category::factory().create().await?;
    let kept = api
        .create(AdvertisementData::new("Kept").category(CategoryRef::Id(category.id)))
        .await?;
    let gone = api
        .create(AdvertisementData::new("Gone").category(CategoryRef::Id(category.id)))
        .await?;
    api.delete(&gone).await?;
    let ids: Vec<i64> = category.advertisements().await?.into_iter().map(|ad| ad.id).collect();
    assert_eq!(ids, [kept.id]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn one_ad_that_fails_to_prune_never_blocks_the_others(app: Application) -> laravel::Result<()> {
    let _ = &app;
    if !common::on_sqlite() {
        return Ok(());
    }
    let api = advertisements().await?;
    let mut expired = Vec::new();
    for name in ["First", "Second", "Third"] {
        expired.push(
            api.create(AdvertisementData::new(name).expires_at(now() - hours(1)))
                .await?,
        );
    }
    let stuck = expired[0].id;
    laravel::db::default_connection()?
        .query(laravel::db::sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER keep_one BEFORE DELETE ON advertisements WHEN OLD.id = {stuck} \
             BEGIN SELECT RAISE(ABORT, 'locked'); END"
        )))
        .unprepared()
        .await?;
    assert_eq!(api.prune(0).await?, 2);
    let left: Vec<i64> = Advertisement::query().pluck(Advertisement::id).await?;
    assert_eq!(left, vec![stuck]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_price_set_in_memory_saves(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = advertisements().await?;
    let mut ad = api.create(AdvertisementData::new("Bike")).await?;
    ad.set_price(Some(&Money::of_minor(990, "EUR")?)).await?;
    assert_eq!(ad.price()?, Some(Money::of_minor(990, "EUR")?));
    let stored = Advertisement::query().find(ad.id).await?.expect("stored");
    assert_eq!(stored.price()?, Some(Money::of_minor(990, "EUR")?));
    ad.set_price(None).await?;
    assert_eq!(ad.price()?, None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn digit_keys_resolve_only_in_their_canonical_form(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let placement = create!(Placement {
        name: Translations::single("en", "Sidebar"),
    })
    .await?;
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let ad = api.publish(&ad, None).await?;
    api.for_ad(&ad).placements().attach(&[(&placement).into()]).await?;
    let id = placement.id;
    assert!(api.for_ad(&ad).runs_in(&id.to_string().as_str().into()).await?);
    // One row never answers to many spellings of its key.
    for spelling in [format!("0{id}"), format!("+{id}"), format!(" {id}")] {
        assert!(
            !api.for_ad(&ad).runs_in(&spelling.as_str().into()).await?,
            "{spelling:?}"
        );
    }
    let padded = api
        .create(AdvertisementData::new("Padded").author(ModelRef::new("user", RefKey::String("07".into()))))
        .await;
    assert!(matches!(padded, Err(AdvertisementsError::UnsupportedKey(_))));
    Ok(())
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    let error = advertisements().await.err().unwrap_or_else(|| panic!("resolved"));
    assert!(
        error.to_string().contains("needs a running Laravel Rust application"),
        "{error}"
    );
}
