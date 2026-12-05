//! Boot checks: invalid settings and a missing media registration stop the application; the
//! migrations can be switched off.

mod common;

use advertisements_for_rust_laravel::{Advertisement, AdvertisementsConfig, AdvertisementsServiceProvider};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_test_application_boots() {
    common::configure()
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn an_invalid_setting_stops_the_boot() {
    for (key, value) in [
        ("ADVERTISEMENTS_KEY_TYPE", "uuid"),
        ("ADVERTISEMENTS_KEY_TYPE", "ulid"),
        ("ADVERTISEMENTS_GEO_MATCH_WHEN_UNKNOWN", "everyone"),
        ("ADVERTISEMENTS_MEDIA_RESPONSIVE_WIDTHS", "320,zero"),
    ] {
        let booted = common::configure().with_env(key, value).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[test]
fn a_malformed_environment_value_stops_the_build() {
    for (key, value) in [
        ("ADVERTISEMENTS_TRACKING_BUFFERED", "maybe"),
        ("ADVERTISEMENTS_GEO_TARGETING", "sometimes"),
    ] {
        let built = std::panic::catch_unwind(|| common::configure().with_env(key, value).create());
        assert!(built.is_err(), "{key}={value} built");
    }
}

#[laravel::test]
async fn advertisements_must_be_registered_with_the_media_library() {
    let booted = testing_for_rust_laravel::app::configure(
        common::DIR,
        media_library_for_rust_laravel::MediaLibraryServiceProvider::default(),
    )
    .with_providers(|providers| {
        providers.add(AdvertisementsServiceProvider);
    })
    .with_envs(common::environment(&[]))
    .create()
    .boot()
    .await;
    let error = booted.expect_err("refused");
    assert!(error.to_string().contains("MediaLibraryServiceProvider"), "{error}");
}

fn create_without_migrations() -> Application {
    common::create_with(&[("ADVERTISEMENTS_RUN_MIGRATIONS", "false")])
}

#[laravel::test(app = create_without_migrations)]
async fn the_host_can_own_the_tables(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert!(Advertisement::query().count().await.is_err(), "no advertisements table");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn settings_read_from_the_environment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let _ = advertisements_for_rust_laravel::advertisements().await?;
    let config = AdvertisementsConfig::current();
    assert!(config.validate().is_ok());
    assert!(config.geo_targeting && config.stamp_events && config.untargeted_match);
    assert_eq!(config.responsive_widths_list()?, None);
    Ok(())
}
