//! What the slug indexes cover: sluggable's locales and maximum length.

use std::sync::Arc;

use sluggable_for_rust_laravel::{ConfigSlugLocales, SlugLocales, SluggableConfig};

fn config() -> SluggableConfig {
    laravel::context::Context::current()
        .and_then(|_| laravel::config().get::<SluggableConfig>().cloned())
        .unwrap_or_else(SluggableConfig::defaults)
}

/// The locales sluggable slugs in: a bound `SlugLocales` (the translatable twin's), else its
/// configured ones.
pub(crate) async fn locales() -> Vec<String> {
    let bound: Option<Arc<dyn SlugLocales>> = if laravel::context::Context::current().is_some() {
        laravel::resolve::<dyn SlugLocales>().await.ok().map(Arc::from)
    } else {
        None
    };
    bound.map_or_else(
        || ConfigSlugLocales::new(config()).supported(),
        |locales| locales.supported(),
    )
}

/// The longest slug.
pub(crate) fn max_length() -> usize {
    usize::try_from(config().max_length.get()).unwrap_or(255)
}
