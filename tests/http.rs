//! Requests: route binding by the localized slug, and serving and tracking from a request (the
//! viewer and the impression data come from the client IP and headers).

mod common;

use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, ImpressionData, Placement, Targeting, Translations, Viewer, advertisements,
};
use laravel::http::Request;
use laravel::model::create;
use laravel::routing::Params;
use laravel::testing::prelude::*;
use sluggable_for_rust_laravel::Sluggable;

async fn show(Params(slug): Params<String>) -> laravel::Result<String> {
    let ad = Advertisement::resolve_route(&slug).await?;
    Ok(ad.localized_name().unwrap_or_default())
}

async fn serve(request: Request) -> laravel::Result<String> {
    let ads = advertisements().await?;
    let viewer = Viewer::from(&request);
    assert_eq!(viewer, Viewer::from_request(&request));
    let Some(ad) = ads.targeted_in(&"sidebar".into(), Some(viewer)).await?.first().await? else {
        return Ok("none".to_owned());
    };
    let event = ads
        .for_ad(&ad)
        .track(Some("sidebar".into()))
        .await?
        .impression(Some(ImpressionData::from_request(&request)))
        .await?;
    Ok(format!(
        "{}:{}",
        ad.id,
        event.and_then(|event| event.country_code).unwrap_or_default()
    ))
}

fn create_with_routes() -> Application {
    common::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/ads/{advertisement}", show);
                route.get("/serve", serve);
            });
        })
        .create()
}

#[laravel::test(app = create_with_routes)]
async fn ads_bind_by_their_localized_slug(app: Application) -> laravel::Result<()> {
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Find Me")).await?;
    app.get("/ads/find-me").await.assert_ok().assert_see("Find Me");
    app.get("/ads/nope").await.assert_not_found();
    api.delete(&ad).await?;
    app.get("/ads/find-me").await.assert_not_found();
    Ok(())
}

#[laravel::test(app = create_with_routes)]
async fn a_request_is_served_and_tracked(app: Application) -> laravel::Result<()> {
    common::fake_geolocation(&app);
    create!(Placement {
        name: Translations::single("en", "Sidebar"),
    })
    .await?;
    app.get("/serve").await.assert_ok().assert_see("none");
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Sale")).await?;
    let mut ad = api.publish(&ad, None).await?;
    api.for_ad(&ad).placements().attach(&["sidebar".into()]).await?;
    ad.set_targeting(Some(Targeting::countries(["DE"]))).await?;
    app.get("/serve").await.assert_ok().assert_see("none");
    ad.set_targeting(None).await?;
    app.get("/serve")
        .header("user-agent", "Agent/1.0")
        .header("referer", "https://example.com/")
        .await
        .assert_ok()
        .assert_see(&format!("{}:", ad.id));
    let event = ad.events().await?.pop().expect("tracked");
    let meta = event.meta.expect("meta");
    assert_eq!(meta.get("user_agent"), Some(&serde_json::json!("Agent/1.0")));
    assert_eq!(meta.get("referrer"), Some(&serde_json::json!("https://example.com/")));
    assert!(meta.get("ip").is_some());
    Ok(())
}
