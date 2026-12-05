//! The package's models, each with its factory.

pub(crate) mod advertisement;
mod advertisement_event;
mod advertisement_placement;
pub(crate) mod category;
mod placement;

pub use advertisement::{Advertisement, AdvertisementFactory};
pub use advertisement_event::{AdvertisementEvent, AdvertisementEventFactory};
pub use advertisement_placement::AdvertisementPlacement;
pub use category::{Category, CategoryFactory};
pub use placement::{Placement, PlacementFactory};

/// Now, on a whole second (what the timestamp columns store).
pub(crate) fn now() -> laravel::time::Timestamp {
    second(laravel::now().timestamp())
}

/// `at` on a whole second, as the timestamp columns store it: a caller's precise moment compares
/// with [`now`] the way the stored value will.
pub(crate) fn second(at: laravel::time::Timestamp) -> laravel::time::Timestamp {
    laravel::time::Timestamp::from_second(at.as_second()).unwrap_or(at)
}

/// The current locale (`en` outside an application).
pub(crate) fn locale() -> String {
    package_toolkit_for_rust_laravel::locale::current()
}
