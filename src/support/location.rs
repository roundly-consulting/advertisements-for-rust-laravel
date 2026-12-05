//! The viewer's location (the PHP `ViewerLocationResolver`): a location as is, an IP located
//! through geolocation. A failed lookup is reported and reads as unknown, so serving and tracking
//! never fail on it. Lookups are memoised per IP for one resolver (one call), so nothing
//! request-scoped outlives it or reaches a queued job.

use std::collections::BTreeMap;

use geolocation_for_rust_laravel::Location;

use crate::targeting::Viewer;

/// Resolves viewers, one lookup per IP.
#[derive(Debug, Default)]
pub(crate) struct LocationResolver {
    memo: BTreeMap<String, Option<Location>>,
}

impl LocationResolver {
    /// `viewer` with its IP located; others as they are.
    pub(crate) async fn viewer(&mut self, viewer: Option<Viewer>) -> Option<Viewer> {
        match viewer? {
            Viewer::Ip(ip) => self.locate(&ip).await.map(Viewer::Location),
            other => Some(other),
        }
    }

    /// The location of `ip`; none when blank, unknown, or the lookup failed (reported).
    pub(crate) async fn locate(&mut self, ip: &str) -> Option<Location> {
        if ip.is_empty() {
            return None;
        }
        if let Some(known) = self.memo.get(ip) {
            return known.clone();
        }
        let found = lookup(ip).await;
        self.memo.insert(ip.to_owned(), found.clone());
        found
    }
}

async fn lookup(ip: &str) -> Option<Location> {
    let api = match geolocation_for_rust_laravel::geolocation().await {
        Ok(api) => api,
        Err(error) => {
            laravel::report(error);
            return None;
        }
    };
    match api.locate_ip(ip).await {
        Ok(location) => location,
        Err(error) => {
            laravel::report(error);
            None
        }
    }
}
