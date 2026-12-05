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
    let now = laravel::now().timestamp();
    laravel::time::Timestamp::from_second(now.as_second()).unwrap_or(now)
}

/// The current locale (`en` outside an application).
pub(crate) fn locale() -> String {
    package_toolkit_for_rust_laravel::locale::current()
}
