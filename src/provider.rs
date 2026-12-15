//! The service provider: config, the API, the creative renderer, the text-ad view, the
//! migrations and the `advertisements:prune` command.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use media_library_for_rust_laravel::ModelRegistry;
use package_toolkit_for_rust_laravel::config::ConfigError;

use crate::NAMESPACE;
use crate::config::{AdvertisementsConfig, FALLBACK_LOCALE};
use crate::contract::AdvertisementsApi;
use crate::creatives::{CreativeRenderer, CreativeResolver};
use crate::error::AdvertisementsError;
use crate::manager::AdvertisementsManager;
use crate::models::{Advertisement, Category, Placement};

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package: config, the [`AdvertisementsApi`], the bundled
/// [`CreativeResolver`] (a host binds its own `Arc<dyn CreativeRenderer>` in `with_services`),
/// the `advertisements::text-ad` view, the migrations (unless `ADVERTISEMENTS_RUN_MIGRATIONS` is
/// off) and the `advertisements:prune` command.
///
/// Creatives live in the media library, so [`Advertisement`] must be registered with its
/// provider; the application refuses to boot otherwise, and on any invalid setting.
///
/// ```no_run
/// # use advertisements_for_rust_laravel::{Advertisement, AdvertisementsServiceProvider};
/// # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
/// # fn app(builder: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
/// builder.with_providers(|providers| {
///     providers.add(MediaLibraryServiceProvider::default().model::<Advertisement>());
///     providers.add(AdvertisementsServiceProvider);
/// })
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct AdvertisementsServiceProvider;

impl ServiceProvider for AdvertisementsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
        // PHP reads a blank `ADVERTISEMENTS_FALLBACK_LOCALE=` as "no fallback", but `Env::get` reads
        // it as unset (the application's fallback): keep the blank so it turns the fallback off.
        if crate::config::env_is_blank(env, FALLBACK_LOCALE) {
            config.section_mut::<AdvertisementsConfig>().fallback_locale = Some(String::new());
        }
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.views().namespace(NAMESPACE, laravel::embed!("resources/views"));
        app.instance_as(Arc::new(AdvertisementsManager) as Arc<dyn AdvertisementsApi>);
        app.instance_as(Arc::new(CreativeResolver) as Arc<dyn CreativeRenderer>);
        // Slug history, `SlugChanged` and the `sluggable:*` commands for the three slugged models.
        sluggable_for_rust_laravel::observe::<Advertisement>(app.events());
        sluggable_for_rust_laravel::observe::<Category>(app.events());
        sluggable_for_rust_laravel::observe::<Placement>(app.events());
        if app.config().section::<AdvertisementsConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let settings = app.config().section::<AdvertisementsConfig>().clone();
        settings.validate().map_err(AdvertisementsError::InvalidConfiguration)?;
        let registered = match laravel::resolve::<ModelRegistry>().await {
            Ok(registry) => registry
                .get(<Advertisement as laravel::model::Model>::META.morph)
                .is_some(),
            Err(_) => false,
        };
        if !registered {
            return Err(AdvertisementsError::InvalidConfiguration(ConfigError::invalid(
                "media-library models",
                "advertisement",
                "advertisements registered with the media library \
                 (MediaLibraryServiceProvider::default().model::<Advertisement>())",
            ))
            .into());
        }
        Ok(())
    }
}
