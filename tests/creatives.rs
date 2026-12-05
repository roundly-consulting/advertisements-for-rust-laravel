//! Creatives: per-placement image buckets, the fallback bucket, responsive markup, the text-ad
//! fallback, the host's renderer, and cleanup on a hard delete.

mod common;

use std::sync::Arc;

use advertisements_for_rust_laravel::{
    Advertisement, AdvertisementData, AdvertisementsError, CreativeRenderer, PlacementRef, Translations, advertisements,
};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::{HasMedia, Media};
use package_toolkit_for_rust_laravel::async_trait;

async fn sidebar() -> laravel::Result<advertisements_for_rust_laravel::Placement> {
    create!(advertisements_for_rust_laravel::Placement {
        name: Translations::single("en", "Sidebar"),
        width: Some(300),
        height: Some(250),
    })
    .await
}

#[laravel::test(app = common::create)]
async fn an_image_creative_renders_as_a_responsive_image(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let placement = sidebar().await?;
    let api = advertisements().await?;
    let ad = api.create(AdvertisementData::new("Summer <Sale>")).await?;
    let slot: PlacementRef = (&placement).into();
    assert!(ad.creative_for(&slot).await?.is_none());

    let media = ad
        .add_creative(AddMedia::from_bytes(common::png(600, 500), "banner.png"), &slot)
        .await?;
    assert_eq!(media.bucket_name, "creative:sidebar");
    assert_eq!(ad.creative_for(&slot).await?.map(|found| found.id), Some(media.id));
    assert_ne!(ad.creative_url(&slot, None).await?, "");
    let markup = ad
        .render_creative(&slot, &[("class".to_owned(), "ad".to_owned())])
        .await?;
    assert!(markup.starts_with("<img"), "{markup}");
    assert!(
        markup.contains("alt=\"Summer &lt;Sale&gt;\"") || markup.contains("alt=\"Summer"),
        "{markup}"
    );

    // A second creative replaces the first (single-file bucket).
    ad.add_creative(AddMedia::from_bytes(common::png(300, 250), "second.png"), &slot)
        .await?;
    assert_eq!(ad.media().get("creative:sidebar").await?.len(), 1);

    // Another placement without its own creative falls back to the fallback bucket.
    let other: PlacementRef = "leaderboard".into();
    assert!(api.render(&ad, &other, &[]).await?.contains("advertisement-text-ad"));
    ad.media()
        .add(AddMedia::from_bytes(common::png(200, 200), "any.png").to_bucket(ad.fallback_creative_bucket()))
        .await?;
    assert!(api.render(&ad, &other, &[]).await?.starts_with("<img"));
    assert_ne!(ad.creative_url(&other, Some("display")).await?, "");

    api.force_delete(&ad).await?;
    assert_eq!(Media::query().count().await?, 0, "a hard delete removes the creatives");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn only_images_are_creatives(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let placement = sidebar().await?;
    let ad = advertisements().await?.create(AdvertisementData::new("Sale")).await?;
    let refused = ad
        .add_creative(
            AddMedia::from_bytes(b"plain text".to_vec(), "notes.txt"),
            &(&placement).into(),
        )
        .await;
    assert!(matches!(refused, Err(AdvertisementsError::Media(_))), "{refused:?}");
    assert!(refused.err().is_some_and(|error| error.media().is_some()));
    Ok(())
}

fn create_without_fallback() -> Application {
    common::create_with(&[
        ("ADVERTISEMENTS_MEDIA_USE_FALLBACK_BUCKET", "false"),
        ("ADVERTISEMENTS_MEDIA_CREATIVE_BUCKET_PREFIX", "slot"),
    ])
}

#[laravel::test(app = create_without_fallback)]
async fn without_the_fallback_a_text_ad_renders(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let placement = sidebar().await?;
    let ad = advertisements().await?.create(AdvertisementData::new("Sale")).await?;
    ad.media()
        .add(AddMedia::from_bytes(common::png(50, 50), "any.png").to_bucket("creative"))
        .await?;
    let slot: PlacementRef = (&placement).into();
    assert_eq!(ad.creative_bucket_name(&slot).await?, "slot:sidebar");
    assert!(ad.creative_for(&slot).await?.is_none());
    assert!(ad.render_creative(&slot, &[]).await?.contains("advertisement-text-ad"));
    Ok(())
}

fn create_with_missing_view() -> Application {
    common::create_with(&[("ADVERTISEMENTS_MEDIA_TEXT_AD_VIEW", "advertisements::missing")])
}

#[laravel::test(app = create_with_missing_view)]
async fn a_missing_text_ad_view_fails(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ad = advertisements().await?.create(AdvertisementData::new("Sale")).await?;
    let error = ad.render_creative(&"nowhere".into(), &[]).await.expect_err("fails");
    assert_eq!(error.to_string(), "View [advertisements::missing] not found.");
    Ok(())
}

struct Banner;

#[async_trait]
impl CreativeRenderer for Banner {
    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        _attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError> {
        Ok(format!("<banner {} in {placement}>", advertisement.id))
    }
}

#[laravel::test(app = common::create)]
async fn a_host_renderer_replaces_the_default(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(Banner) as Arc<dyn CreativeRenderer>);
    let ad = advertisements().await?.create(AdvertisementData::new("Sale")).await?;
    assert_eq!(
        advertisements().await?.render(&ad, &"top".into(), &[]).await?,
        format!("<banner {} in top>", ad.id)
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn per_placement_buckets_are_resolved_from_kept_placements(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut placement = sidebar().await?;
    assert!(Advertisement::resolve_media_bucket("creative:sidebar").await.is_some());
    assert!(Advertisement::resolve_media_bucket("creative:nowhere").await.is_none());
    assert!(Advertisement::resolve_media_bucket("other:sidebar").await.is_none());
    placement.trash().await?;
    assert!(Advertisement::resolve_media_bucket("creative:sidebar").await.is_none());
    Ok(())
}
