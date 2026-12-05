//! Creatives (the PHP `HasAdvertisementMedia` + `CreativeResolver`): visual creatives live in the
//! media library, one single-file bucket per placement (`{prefix}:{placement-slug}`, with a
//! `display` variant fit to the placement's size) plus a size-less fallback bucket. Rendering
//! shows the creative as a responsive `<img>`, else a text ad from a view.

use std::collections::BTreeMap;

use laravel::config::Config;
use laravel::view::{Html, data, view};
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::{Fit, HasMedia, Media, MediaBucket, MediaBuckets, Variant, media_library};
use package_toolkit_for_rust_laravel::async_trait;

use crate::config::AdvertisementsConfig;
use crate::data::PlacementRef;
use crate::error::AdvertisementsError;
use crate::models::{Advertisement, Placement};
use crate::support::{attributes, resolvers};

/// The image types a creative may be.
pub const CREATIVE_MIME_TYPES: [&str; 5] = ["image/jpeg", "image/png", "image/webp", "image/gif", "image/avif"];

/// Renders an advertisement in a placement. The default is [`CreativeResolver`]; a host binds its
/// own as `Arc<dyn CreativeRenderer>` in `with_services` (the PHP `CreativeRenderer` binding).
#[async_trait]
pub trait CreativeRenderer: Send + Sync {
    /// The markup for `advertisement` in `placement`, with the caller's HTML `attributes` (in
    /// order).
    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError>;
}

/// The bundled renderer: the placement's (or the fallback) image creative as a responsive
/// `<img>` (`alt` defaults to the ad's name), else the text-ad view
/// (`ADVERTISEMENTS_MEDIA_TEXT_AD_VIEW`, default `advertisements::text-ad`).
///
/// The text-ad view gets `advertisement`, `placement` (or none), `name`, `description` (none when
/// blank), `price` (formatted in the current locale, or none) and `attributes`: the attribute
/// markup, already merged and escaped as Blade's attribute bag does (`class` and `style` appended
/// to the defaults, anything else replacing them).
#[derive(Debug, Clone, Copy, Default)]
pub struct CreativeResolver;

#[async_trait]
impl CreativeRenderer for CreativeResolver {
    async fn render(
        &self,
        advertisement: &Advertisement,
        placement: &PlacementRef,
        given: &[(String, String)],
    ) -> Result<String, AdvertisementsError> {
        let config = AdvertisementsConfig::current();
        if let Some(media) = creative_for(advertisement, placement).await?
            && media.is_image()
        {
            let mut attributes: BTreeMap<String, String> = given.iter().cloned().collect();
            attributes
                .entry("alt".to_owned())
                .or_insert_with(|| advertisement.localized_name().unwrap_or_default());
            let library = media_library().await?;
            return Ok(library
                .responsive_image(&media, config.display_variant(), &attributes)
                .await?);
        }
        text_ad(
            advertisement,
            resolvers::placement(placement).await?.as_ref(),
            given,
            &config,
        )
    }
}

fn text_ad(
    advertisement: &Advertisement,
    placement: Option<&Placement>,
    given: &[(String, String)],
    config: &AdvertisementsConfig,
) -> Result<String, AdvertisementsError> {
    let name = config.text_ad_view();
    if !laravel::view::exists(name) {
        return Err(AdvertisementsError::ViewNotFound(name.to_owned()));
    }
    let mut styles = Vec::new();
    if let Some(width) = placement.and_then(|placement| placement.width) {
        styles.push(format!("width:{width}px"));
    }
    if let Some(height) = placement.and_then(|placement| placement.height) {
        styles.push(format!("height:{height}px"));
    }
    let mut defaults = vec![("class", "advertisement-text-ad".to_owned())];
    if !styles.is_empty() {
        defaults.push(("style", format!("{};", styles.join(";"))));
    }
    defaults.push(("data-advertisement", advertisement.id.to_string()));
    let markup = attributes::render(&attributes::merge(&defaults, given));

    let price = match advertisement.price()? {
        Some(price) => Some(price.format()?),
        None => None,
    };
    let description = advertisement
        .localized_description()
        .filter(|description| !php_trim(description).is_empty());
    // Escaped here as PHP's `e()` does (minijinja's escaper also encodes `'` and `/` differently),
    // then passed as markup.
    let safe = |text: Option<String>| text.map(|text| Html::raw(attributes::escape(&text)));
    let mut rendered = view(
        name,
        data! {
            advertisement => advertisement,
            placement => placement,
        },
    )
    .with_html("attributes", Html::raw(markup))
    .with_html(
        "name",
        Html::raw(attributes::escape(&advertisement.localized_name().unwrap_or_default())),
    );
    if let Some(description) = safe(description) {
        rendered = rendered.with_html("description", description);
    }
    if let Some(price) = safe(price) {
        rendered = rendered.with_html("price", price);
    }
    let html = rendered.render()?.into_string();
    Ok(php_trim(&html).to_owned())
}

fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// The media bucket of `advertisement`'s creative for `placement`: `{prefix}:{slug}` (an id
/// names its kept placement's slug, `""` when there is none; a digit-only key is tried as a slug,
/// then an id, else kept as given).
///
/// # Errors
///
/// A database error.
pub async fn creative_bucket_name(placement: &PlacementRef) -> Result<String, AdvertisementsError> {
    let config = AdvertisementsConfig::current();
    let slug = match placement {
        PlacementRef::Model { slug, .. } => slug.clone(),
        PlacementRef::Id(id) => Placement::query()
            .filter(Placement::id.eq(*id) & Placement::kept())
            .value(Placement::slug)
            .await?
            .unwrap_or_default(),
        PlacementRef::Key(key) if !resolvers::is_key(key) => key.clone(),
        PlacementRef::Key(key) => resolvers::placement(placement)
            .await?
            .map_or_else(|| key.clone(), |placement| placement.slug),
    };
    Ok(format!("{}:{slug}", config.creative_bucket_prefix()))
}

/// The creative for `placement`: the placement bucket's, else (with the fallback on) the fallback
/// bucket's.
///
/// # Errors
///
/// A media or database error.
pub async fn creative_for(
    advertisement: &Advertisement,
    placement: &PlacementRef,
) -> Result<Option<Media>, AdvertisementsError> {
    let config = AdvertisementsConfig::current();
    let media = advertisement.media();
    if let Some(found) = media.first(&creative_bucket_name(placement).await?).await? {
        return Ok(Some(found));
    }
    if config.use_fallback_bucket {
        return Ok(media.first(config.fallback_bucket()).await?);
    }
    Ok(None)
}

/// The URL of the creative for `placement` in `variant` (none: the display variant), falling back
/// as [`creative_for`] does; the bucket's fallback URL or `""` without one.
///
/// # Errors
///
/// A media or database error.
pub async fn creative_url(
    advertisement: &Advertisement,
    placement: &PlacementRef,
    variant: Option<&str>,
) -> Result<String, AdvertisementsError> {
    let config = AdvertisementsConfig::current();
    let variant = variant.unwrap_or_else(|| config.display_variant());
    let media = advertisement.media();
    let bucket = creative_bucket_name(placement).await?;
    if media.has(&bucket).await? {
        return Ok(media.url(&bucket, variant).await?);
    }
    if config.use_fallback_bucket && media.has(config.fallback_bucket()).await? {
        return Ok(media.url(config.fallback_bucket(), variant).await?);
    }
    Ok(media.url(&bucket, variant).await?)
}

/// Stores `file` as `advertisement`'s creative for `placement` (replacing the one there).
///
/// # Errors
///
/// A media error (a type the bucket refuses, …) or a database error.
pub async fn add_creative(
    advertisement: &Advertisement,
    file: AddMedia,
    placement: &PlacementRef,
) -> Result<Media, AdvertisementsError> {
    let bucket = creative_bucket_name(placement).await?;
    Ok(advertisement.media().add(file.to_bucket(bucket)).await?)
}

/// Deletes every creative of `advertisement` (trashed media too) with its files.
///
/// # Errors
///
/// A media or database error.
pub async fn delete_creatives(advertisement: &Advertisement) -> Result<(), AdvertisementsError> {
    let stored = Media::query()
        .filter(
            Media::model_type.eq(Some(<Advertisement as laravel::model::Model>::META.morph.to_owned()))
                & Media::model_id.eq(Some(advertisement.id.to_string())),
        )
        .get()
        .await?;
    if stored.is_empty() {
        return Ok(());
    }
    let library = media_library().await?;
    for media in &stored {
        library.delete(media).await?;
    }
    Ok(())
}

fn configure(bucket: MediaBucket, config: &AdvertisementsConfig, size: Option<(i64, i64)>) -> MediaBucket {
    let mut bucket = bucket
        .single_file()
        .accepts_mime_types(CREATIVE_MIME_TYPES)
        .responsive_widths(config.responsive_widths_list().ok().flatten());
    if let Some(disk) = config.media_disk() {
        bucket = bucket.use_disk(disk);
    }
    let variant = config.display_variant().to_owned();
    bucket.register_variants(move |registrar| {
        let mut display = Variant::new(variant);
        if let Some((width, height)) = size
            && let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height))
        {
            display = display.width(width).height(height).fit(Fit::Cover);
        }
        registrar.add(display);
    })
}

impl HasMedia for Advertisement {
    fn register_media_buckets_with(buckets: &mut MediaBuckets, config: &Config) {
        let settings = config.get::<AdvertisementsConfig>().cloned().unwrap_or_default();
        buckets.add(configure(MediaBucket::new(settings.fallback_bucket()), &settings, None));
    }

    // One bucket per placement row: `{prefix}:{slug}`, sized to the placement.
    async fn resolve_media_bucket(name: &str) -> Option<MediaBucket> {
        let config = AdvertisementsConfig::current();
        let slug = name.strip_prefix(&format!("{}:", config.creative_bucket_prefix()))?;
        let placement = Placement::query()
            .filter(Placement::slug.eq(slug.to_owned()) & Placement::kept())
            .first()
            .await
            .ok()
            .flatten()?;
        let size = placement.width.zip(placement.height);
        Some(configure(MediaBucket::new(name), &config, size))
    }
}

/// The PHP twin's `HasAdvertisementMedia` methods.
impl Advertisement {
    /// Stores `file` as the creative for `placement`, replacing the one there (the PHP
    /// `addCreative`).
    ///
    /// # Errors
    ///
    /// A media error (a type the bucket refuses, …) or a database error.
    pub async fn add_creative(&self, file: AddMedia, placement: &PlacementRef) -> Result<Media, AdvertisementsError> {
        add_creative(self, file, placement).await
    }

    /// The creative for `placement`, else the fallback bucket's (the PHP `creativeFor`).
    ///
    /// # Errors
    ///
    /// A media or database error.
    pub async fn creative_for(&self, placement: &PlacementRef) -> Result<Option<Media>, AdvertisementsError> {
        creative_for(self, placement).await
    }

    /// The creative URL for `placement` in `variant` (none: the display variant).
    ///
    /// # Errors
    ///
    /// A media or database error.
    pub async fn creative_url(
        &self,
        placement: &PlacementRef,
        variant: Option<&str>,
    ) -> Result<String, AdvertisementsError> {
        creative_url(self, placement, variant).await
    }

    /// The markup for the ad in `placement` (the API's [`render`](crate::AdvertisementsApi::render)).
    ///
    /// # Errors
    ///
    /// A media, view or database error.
    pub async fn render_creative(
        &self,
        placement: &PlacementRef,
        attributes: &[(String, String)],
    ) -> Result<String, AdvertisementsError> {
        crate::advertisements().await?.render(self, placement, attributes).await
    }

    /// The media bucket of the creative for `placement` (`{prefix}:{slug}`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn creative_bucket_name(&self, placement: &PlacementRef) -> Result<String, AdvertisementsError> {
        creative_bucket_name(placement).await
    }

    /// The size-less fallback bucket.
    #[must_use]
    pub fn fallback_creative_bucket(&self) -> String {
        AdvertisementsConfig::current().fallback_bucket().to_owned()
    }

    /// The creative variant rendered.
    #[must_use]
    pub fn display_variant(&self) -> String {
        AdvertisementsConfig::current().display_variant().to_owned()
    }

    /// Deletes every creative (trashed media too) with its files (the PHP `deleteCreatives`).
    ///
    /// # Errors
    ///
    /// A media or database error.
    pub async fn delete_creatives(&self) -> Result<(), AdvertisementsError> {
        delete_creatives(self).await
    }
}
