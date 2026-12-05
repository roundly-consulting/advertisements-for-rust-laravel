//! Advertisements for Laravel Rust: ad listings with placements, categories, money prices,
//! localized slugs, a status lifecycle from the publish and expiry dates, geo targeting, image
//! or text creatives and impression/click tracking with atomic counters.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`advertisements()`]: the facade stand-in, resolving the [`AdvertisementsApi`] contract
//!   from the container (a test can swap in [`AdvertisementsFake`]);
//! - [`AdvertisementsManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register the provider, with [`Advertisement`] on the media library (its creatives live there):
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(MediaLibraryServiceProvider::default().model::<Advertisement>());
//!     providers.add(AdvertisementsServiceProvider);
//! });
//! ```
//!
//! **Soft deletes.** Laravel Rust has no global scopes, so `Advertisement::query()` returns
//! trashed rows too. The API's [`query`](AdvertisementsApi::query) and
//! [`active`](AdvertisementsApi::active), the scopes and every package read filter
//! [`Advertisement::kept`] themselves; add it to your own queries.

use laravel::container::Inject;

pub mod actions;
mod commands;
mod config;
mod contract;
mod creatives;
pub mod data;
mod enums;
mod error;
pub mod events;
mod fake;
mod handle;
mod jobs;
mod manager;
mod models;
mod placements;
mod provider;
mod scopes;
mod support;
mod targeting;
mod translations;

pub use config::{AdvertisementsConfig, UNKNOWN_ALL, UNKNOWN_UNTARGETED_ONLY};
pub use contract::AdvertisementsApi;
pub use creatives::{CREATIVE_MIME_TYPES, CreativeRenderer, CreativeResolver};
pub use data::{AdvertisementData, CategoryRef, ImpressionData, Meta, PlacementRef};
pub use enums::{AdvertisementEventType, AdvertisementStatus};
pub use error::AdvertisementsError;
pub use fake::{AdvertisementsFake, RecordedEvent, RecordedPlacements};
pub use handle::{AdvertisementHandle, AdvertisementPlacements, AdvertisementTracker};
pub use jobs::RecordAdvertisementEventJob;
pub use manager::AdvertisementsManager;
pub use models::{
    Advertisement, AdvertisementEvent, AdvertisementEventFactory, AdvertisementFactory, AdvertisementPlacement,
    Category, CategoryFactory, Placement, PlacementFactory,
};
pub use provider::AdvertisementsServiceProvider;
pub use scopes::AdvertisementQuery;
pub use targeting::{Targeting, TargetingPolicy, Viewer};
pub use translations::Translations;

/// The view namespace: `advertisements::text-ad`.
pub const NAMESPACE: &str = "advertisements";

/// The package's API, as registered in the container: the manager, or a fake in tests.
pub async fn advertisements() -> laravel::Result<Inject<dyn AdvertisementsApi>> {
    laravel::resolve::<dyn AdvertisementsApi>().await
}
