//! Authors keyed by UUID or ULID (`ADVERTISEMENTS_KEY_TYPE=uuid|ulid`), built with the
//! `uuid-keys` / `ulid-keys` feature:
//! `cargo test --features sqlite,uuid-keys --test string_keys`. The PHP twin's `morphKey` author
//! columns under `advertisements.key_type`.

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]

mod common;

use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementsError, ModelRef, RefKey, advertisements, author_key_type,
};
use laravel::testing::prelude::*;

fn keyed() -> Application {
    common::create_with(&[("ADVERTISEMENTS_KEY_TYPE", author_key_type())])
}

fn key() -> String {
    if author_key_type() == "uuid" {
        "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192".to_owned()
    } else {
        "01hzy3m5q8v2n4k6r9t0w1x2y3".to_owned()
    }
}

/// `01Hzy3…`: upper and lower case letters in one key (a UUID keeps its digits only).
fn mixed_case(key: &str) -> String {
    if author_key_type() == "uuid" {
        return "not-a-uuid-either".to_owned();
    }
    key.char_indices()
        .map(|(at, c)| if at % 2 == 0 { c.to_ascii_uppercase() } else { c })
        .collect()
}

#[laravel::test(app = keyed)]
async fn a_string_keyed_author_is_stored_and_read_back(_app: Application) -> laravel::Result<()> {
    let seller = ModelRef::new("seller", RefKey::String(key()));
    let api = advertisements().await?;
    let ad = api
        .create(AdvertisementData::new("Bike").author(seller.clone()))
        .await?;
    assert_eq!(ad.author(), Some(seller.clone()));

    let found = Advertisement::query()
        .filter(Advertisement::for_author(&seller))
        .get()
        .await?;
    assert_eq!(found.iter().map(|ad| ad.id).collect::<Vec<_>>(), [ad.id]);
    let other = ModelRef::new("seller", RefKey::String(key().replace('0', "1")));
    let none = Advertisement::query()
        .filter(Advertisement::for_author(&other))
        .count()
        .await?;
    assert_eq!(none, 0);

    let ad = api.update(&ad, AdvertisementData::new("Bike").without_author()).await?;
    assert_eq!(ad.author(), None);
    Ok(())
}

#[laravel::test(app = keyed)]
async fn an_integer_or_malformed_key_is_refused(_app: Application) -> laravel::Result<()> {
    let api = advertisements().await?;
    for author in [
        ModelRef::new("seller", RefKey::Int(7)),
        ModelRef::new("seller", RefKey::String("not-a-key".into())),
        // One case only: a mixed-case ULID is another key.
        ModelRef::new("seller", RefKey::String(mixed_case(&key()))),
    ] {
        let refused = api.create(AdvertisementData::new("Bike").author(author)).await;
        let Err(error @ AdvertisementsError::UnsupportedKey(_)) = refused else {
            panic!("accepted");
        };
        assert!(
            error.to_string().starts_with(&format!(
                "Only {} model keys are supported",
                author_key_type().to_ascii_uppercase()
            )),
            "{error}"
        );
    }
    Ok(())
}

#[laravel::test]
async fn the_bigint_key_type_stops_this_build() {
    let booted = common::configure_with(&[("ADVERTISEMENTS_KEY_TYPE", "bigint")])
        .create()
        .boot()
        .await;
    assert!(
        booted.is_err(),
        "a bigint key type booted a {} build",
        author_key_type()
    );
}

/// PHP's `HasUlids` stores keys lower case: a ULID author is written lower case, matches the rows
/// PHP wrote, and reads back as the same lower-case reference whatever case it came in.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn ulid_authors_are_stored_and_matched_lower_case(_app: Application) -> laravel::Result<()> {
    let upper = ModelRef::new("seller", RefKey::String(key().to_ascii_uppercase()));
    let lower = ModelRef::new("seller", RefKey::String(key()));
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Bike").author(upper)).await?;

    let stored: Vec<String> = laravel::db::table("advertisements")
        .select(["author_id"])
        .pluck("author_id")
        .await?;
    assert_eq!(stored, [key()]);
    assert_eq!(ad.author(), Some(lower.clone()));

    let found = Advertisement::query()
        .filter(Advertisement::for_author(&lower))
        .get()
        .await?;
    assert_eq!(found.iter().map(|ad| ad.id).collect::<Vec<_>>(), [ad.id]);
    Ok(())
}
