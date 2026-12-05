//! The test application (the media library with advertisements registered, sluggable, money,
//! geolocation with a fake, and the advertisements provider), the `User` host fixture, and the
//! PHP contract helpers.

#![allow(dead_code, missing_docs)]

use std::io::Cursor;
use std::sync::{Arc, LazyLock, Mutex};

use advertisements_for_rust_laravel::events::{
    AdvertisementArchived, AdvertisementCreated, AdvertisementDeleted, AdvertisementExpired, AdvertisementPublished,
    AdvertisementUnpublished, AdvertisementUpdated, ClickRecorded, ImpressionRecorded,
};
use advertisements_for_rust_laravel::{Advertisement, AdvertisementEvent, AdvertisementsServiceProvider};
use geolocation_for_rust_laravel::{
    GeolocationApi, GeolocationFake, GeolocationServiceProvider, GeolocationType, Location,
};
use http_client_rate_limits_for_rust_laravel::HttpClientRateLimitsServiceProvider;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use money_for_rust_laravel::MoneyServiceProvider;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Value, json};
use sluggable_for_rust_laravel::SluggableServiceProvider;

laravel::db::migrations!(pub fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// The scenario's author (morph `user`, as the PHP morph map names it).
#[model(table = "users", morph = "user")]
pub struct User {
    pub id: i64,
    pub created_at: Option<laravel::time::Timestamp>,
    pub updated_at: Option<laravel::time::Timestamp>,
}

pub async fn user() -> laravel::Result<User> {
    create!(User {}).await
}

pub fn r(user: &User) -> ModelRef {
    ModelRef::of(user)
}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// The database (in-memory SQLite unless the CI leg says otherwise), the `sync` queue, and `envs`.
pub fn environment(envs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
        ("APP_FALLBACK_LOCALE".to_owned(), "en".to_owned()),
        ("SLUGGABLE_SUPPORTED_LOCALES".to_owned(), "en,de,sk".to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    all
}

/// The providers a host registers next to the advertisements provider.
pub fn base(envs: &[(&str, &str)]) -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, MediaLibraryServiceProvider::default().model::<Advertisement>())
        .with_providers(|providers| {
            providers.add(SluggableServiceProvider);
            providers.add(MoneyServiceProvider);
            providers.add(HttpClientRateLimitsServiceProvider);
            providers.add(GeolocationServiceProvider);
        })
        // No lookup ever leaves the test process: an empty fake answers until a test seeds one.
        .with_services(|app| {
            app.instance_as(Arc::new(GeolocationFake::new()) as Arc<dyn GeolocationApi>);
        })
        .with_envs(environment(envs))
        .with_migrations(fixture_migrations())
        .refresh_database()
}

pub fn configure_with(envs: &[(&str, &str)]) -> ApplicationBuilder {
    base(envs).with_providers(|providers| {
        providers.add(AdvertisementsServiceProvider);
    })
}

pub fn configure() -> ApplicationBuilder {
    configure_with(&[])
}

pub fn create() -> Application {
    configure().create()
}

pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(envs).create()
}

/// A location as the PHP contract's `location()` helper builds it.
pub fn location(country: &str, latitude: f64, longitude: f64, city: &str, region: &str) -> Location {
    let mut location = Location::new(
        format!("{city} {country}").trim(),
        "",
        city,
        country,
        latitude,
        longitude,
        GeolocationType::Ip,
    );
    location.region = region.to_owned();
    location
}

/// Swaps in a geolocation fake answering the scenario's IPs.
pub fn fake_geolocation(app: &Application) -> Arc<GeolocationFake> {
    let fake = Arc::new(
        GeolocationFake::new()
            .seed(
                "1.2.3.4",
                location("SK", 48.1486, 17.1077, "Bratislava", "Bratislavský"),
            )
            .seed("5.6.7.8", location("DE", 52.52, 13.405, "Berlin", ""))
            .seed("7.7.7.7", location("", 10.5, 20.25, "Nowhere", "")),
    );
    app.swap_as(Arc::clone(&fake) as Arc<dyn GeolocationApi>);
    fake
}

/// A `width`×`height` PNG.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([
            u8::try_from(x * 5 % 255).unwrap_or(0),
            u8::try_from(y * 3 % 255).unwrap_or(0),
            60,
        ])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("encodes");
    bytes
}

/// JSON as PHP's `JSON_PRETTY_PRINT` writes it (four spaces), with the trailing newline.
pub fn php_json(value: &Value) -> String {
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).expect("serializes");
    String::from_utf8(out).expect("utf-8") + "\n"
}

/// The events the recording application dispatched, in order (one recording test per binary).
pub static EVENTS: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(Mutex::default);

fn push(value: Value) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push(value);
    }
}

fn lifecycle(name: &str, ad: &Advertisement) -> Value {
    json!({
        "event": name,
        "advertisement": ad.id,
        "status": ad.effective_status().as_str(),
        "trashed": ad.deleted_at.is_some(),
    })
}

fn tracked(name: &str, event: &AdvertisementEvent) -> Value {
    json!({
        "event": name,
        "event_row": event.id,
        "advertisement": event.advertisement_id,
        "placement": event.placement_id,
        "type": event.r#type.as_str(),
        "country_code": event.country_code,
    })
}

/// Records every package event into [`EVENTS`], as the PHP contract scenario's listeners do.
pub fn recording(builder: ApplicationBuilder) -> ApplicationBuilder {
    macro_rules! record {
        ($events:ident, $event:ty, |$e:ident| $value:expr) => {{
            $events.listen(async |$e: laravel::event::Event<$event>| {
                push($value);
                Ok::<(), laravel::Error>(())
            });
        }};
    }
    builder.with_events(|events, _config| {
        record!(events, AdvertisementCreated, |e| lifecycle(
            "AdvertisementCreated",
            &e.advertisement
        ));
        record!(events, AdvertisementUpdated, |e| lifecycle(
            "AdvertisementUpdated",
            &e.advertisement
        ));
        record!(events, AdvertisementPublished, |e| lifecycle(
            "AdvertisementPublished",
            &e.advertisement
        ));
        record!(events, AdvertisementUnpublished, |e| lifecycle(
            "AdvertisementUnpublished",
            &e.advertisement
        ));
        record!(events, AdvertisementExpired, |e| lifecycle(
            "AdvertisementExpired",
            &e.advertisement
        ));
        record!(events, AdvertisementArchived, |e| lifecycle(
            "AdvertisementArchived",
            &e.advertisement
        ));
        record!(events, AdvertisementDeleted, |e| lifecycle(
            "AdvertisementDeleted",
            &e.advertisement
        ));
        record!(events, ImpressionRecorded, |e| tracked("ImpressionRecorded", &e.event));
        record!(events, ClickRecorded, |e| tracked("ClickRecorded", &e.event));
    })
}
