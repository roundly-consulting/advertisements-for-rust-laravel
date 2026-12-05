//! The package's events, with the PHP twin's names and fields. Each runs its listeners where it
//! is dispatched, after the action's own write (and its transaction) is done.

use laravel::event::Event;

use crate::models::{Advertisement, AdvertisementEvent};

macro_rules! lifecycle_event {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Event)]
        #[event(at_dispatch)]
        pub struct $name {
            /// The advertisement, as saved.
            pub advertisement: Advertisement,
        }
    };
}

lifecycle_event!(
    /// An advertisement was created.
    AdvertisementCreated
);
lifecycle_event!(
    /// An advertisement was edited.
    AdvertisementUpdated
);
lifecycle_event!(
    /// An advertisement was published (now or from a future moment).
    AdvertisementPublished
);
lifecycle_event!(
    /// An advertisement was taken back to draft.
    AdvertisementUnpublished
);
lifecycle_event!(
    /// An advertisement's expiry was set.
    AdvertisementExpired
);
lifecycle_event!(
    /// An advertisement was archived.
    AdvertisementArchived
);
lifecycle_event!(
    /// An advertisement was deleted: soft-deleted (its `deleted_at` set), or for good (pruned or
    /// force-deleted; its `deleted_at` as it was).
    AdvertisementDeleted
);

/// An impression was recorded.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ImpressionRecorded {
    /// The tracking row.
    pub event: AdvertisementEvent,
}

/// A click was recorded.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct ClickRecorded {
    /// The tracking row.
    pub event: AdvertisementEvent,
}
