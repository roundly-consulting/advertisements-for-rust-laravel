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
        "01HZY3M5Q8V2N4K6R9T0W1X2Y3".to_owned()
    }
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
