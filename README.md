<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/advertisements-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=advertisements-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/advertisements-for-rust-laravel/main/art/hero.png" alt="Advertisements for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/advertisements-for-rust-laravel"><img src="https://img.shields.io/crates/v/advertisements-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/advertisements-for-rust-laravel"><img src="https://img.shields.io/docsrs/advertisements-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/advertisements-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/advertisements-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/advertisements-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/advertisements-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=advertisements-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Advertisements for Rust Laravel

Ad listings for Laravel Rust: placements, categories, money prices, localized slugs, a status
lifecycle from the publish and expiry dates, geo targeting, image or text creatives, and
impression/click tracking with atomic counters. The Rust twin of `advertisements-for-laravel`:
same tables, same rules.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add advertisements-for-rust-laravel
cargo add media-library-for-rust-laravel
cargo add sluggable-for-rust-laravel
cargo add money-for-rust-laravel
cargo add geolocation-for-rust-laravel
cargo add http-client-rate-limits-for-rust-laravel
```

Your code names the providers and types of the crates it builds on, which it doesn't re-export.
The crate's `sqlite`, `postgres` and `mysql` features are for standalone builds, tests and docs.rs
only: the host's own `laravel-rust` driver feature (`database-sqlite`, `database-postgres` or
`database-mysql`) completes the build.

Register the providers it builds on, then its own (creatives live in the media library):

```rust
Application::configure().with_providers(|providers| {
    providers.add(MediaLibraryServiceProvider::default().model::<Advertisement>());
    providers.add(SluggableServiceProvider);
    providers.add(MoneyServiceProvider);
    providers.add(HttpClientRateLimitsServiceProvider);
    providers.add(GeolocationServiceProvider);
    providers.add(AdvertisementsServiceProvider);
});
```

## Usage

```rust
use advertisements_for_rust_laravel::{AdvertisementData, ImpressionData, Viewer, advertisements};
use money_for_rust_laravel::Money;

let ads = advertisements().await?;
let ad = ads
    .create(AdvertisementData::new("Summer Sale").price(Money::of_major("19.99", "EUR")?))
    .await?;
let ad = ads.publish(&ad, None).await?;
ads.for_ad(&ad).placements().attach(&["sidebar".into()]).await?;

// Serve an ad the visitor's location may see (`Viewer::from_request(&request)` in a handler),
// render it and count the impression.
let viewer = Viewer::Country("SK".to_owned());
if let Some(shown) = ads.targeted_in(&"sidebar".into(), Some(viewer)).await?.first().await? {
    let html = ads.render(&shown, &"sidebar".into(), &[]).await?;
    ads.for_ad(&shown)
        .track(Some("sidebar".into()))
        .await?
        .impression(Some(ImpressionData::new().ip("203.0.113.7")))
        .await?;
}
```

Tests swap in the fake, which records tracking instead of writing it:

```rust
let fake = Arc::new(AdvertisementsFake::default());
app.swap_as(fake.clone() as Arc<dyn AdvertisementsApi>);
// … run the code under test …
fake.assert_click_recorded(|event| event.advertisement.id == ad.id);
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/advertisements-for-rust-laravel](https://roundly-consulting.com/open-source/docs/advertisements-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=advertisements-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=advertisements-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=advertisements-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
