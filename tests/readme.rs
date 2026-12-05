//! The README's usage example, run as written.

mod common;

use std::sync::Arc;

use advertisements_for_rust_laravel::{
    AdvertisementData, AdvertisementsApi, AdvertisementsFake, ImpressionData, Placement, Translations, Viewer,
    advertisements,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use money_for_rust_laravel::Money;

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    create!(Placement {
        name: Translations::single("en", "Sidebar"),
        width: Some(300),
        height: Some(250),
    })
    .await?;

    // README: start
    let ads = advertisements().await?;
    let ad = ads
        .create(AdvertisementData::new("Summer Sale").price(Money::of_major("19.99", "EUR")?))
        .await?;
    let ad = ads.publish(&ad, None).await?;
    ads.for_ad(&ad).placements().attach(&["sidebar".into()]).await?;

    // Serve an ad the visitor's location may see (`Viewer::from_request(&request)` in a handler),
    // render it and count the impression.
    let viewer = Viewer::Country("SK".to_owned());
    if let Some(shown) = ads.targeted_in(&"sidebar".into(), Some(viewer)).await?.first().await? {
        let html = ads.render(&shown, &"sidebar".into(), &[]).await?;
        ads.for_ad(&shown)
            .track(Some("sidebar".into()))
            .await?
            .impression(Some(ImpressionData::new().ip("203.0.113.7")))
            .await?;
        assert!(html.contains("€19.99"));
    }
    // README: end

    let ad = advertisements_for_rust_laravel::Advertisement::query()
        .find(ad.id)
        .await?
        .expect("exists");
    assert_eq!(ad.impressions(), 1);
    Ok(())
}

fn create_without_stamping() -> Application {
    common::create_with(&[("ADVERTISEMENTS_GEO_STAMP", "false")])
}

#[laravel::test(app = create_without_stamping)]
async fn the_readme_fake_works(app: Application) -> laravel::Result<()> {
    let ad = advertisements().await?.create(AdvertisementData::new("Sale")).await?;
    let ad = advertisements().await?.publish(&ad, None).await?;

    // README fake: start
    let fake = Arc::new(AdvertisementsFake::default());
    app.swap_as(fake.clone() as Arc<dyn AdvertisementsApi>);
    // … run the code under test …
    advertisements()
        .await?
        .for_ad(&ad)
        .track(None)
        .await?
        .click(None)
        .await?;
    fake.assert_click_recorded(|event| event.advertisement.id == ad.id);
    // README fake: end
    Ok(())
}
