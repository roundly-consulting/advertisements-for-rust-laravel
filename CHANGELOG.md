# Changelog

All notable changes to `advertisements-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates (toolkit, enums,
  geolocation, media-library, money, sluggable).
- **Breaking:** with `ulid-keys`, `AuthorId` is `laravel::str::Ulid` (the toolkit's `LowerUlid` is
  gone). Author ULIDs still bind, store and print lower case; a mixed-case author key is still
  refused (`UnsupportedKey`).

## 0.1.0 - 2026-12-16

### Fixed

- Pruning counts an ad whose row went even when an `AdvertisementDeleted` listener then fails
  (reported on its own); `force_delete` still returns the listener's error.
- Category and placement slugs stay reserved by trashed rows (their unique index covers them)
  under `SLUGGABLE_INCLUDE_TRASHED=false` too.
- A blank `ADVERTISEMENTS_FALLBACK_LOCALE` turns the fallback off, as documented and in PHP
  (Laravel Rust read it as unset, so the application's fallback applied).
- Attaching, detaching and syncing placements is all or nothing: a failing id changes no row.
- Slug history works: the provider observes ads, categories and placements with sluggable.
- A moment passed to `publish`, `expire` or the data is cut to the second, so `publish(now)`
  publishes at once.
- Pruning reports an ad that fails to go and carries on; a force delete removes the row before the
  creatives.
- The buffered job skips an ad trashed since the dispatch.
- A trash is a quiet write: no `Updated<M>` event, as Eloquent's soft delete.
- A failing tracking listener is reported instead of failing a stored record (no double count on
  retry).
- The targeting pre-pass reads only `id` and `targeting`.
- `AdvertisementEvent::tracked()` hides trashed ads.
- A digit-only placement or category reference and a string author key are read only in canonical
  form: `"05"` no longer names row 5 (PHP twin too).
- `advertisements()` and the creative renderer lookup return `NoApplication` outside a running
  application instead of panicking.

### Added

- `Category::advertisements()`, `AdvertisementEvent::placement()`, `Advertisement::set_price` and
  `From<&Request> for Viewer`.
- UUID and ULID author keys: the `uuid-keys` / `ulid-keys` features (`AuthorId`,
  `author_key_type()`), matching `ADVERTISEMENTS_KEY_TYPE=uuid|ulid`.
- `ModelRef`, `RefKey`, `async_trait` and the enum `Helpers` are re-exported at the crate root.
- CI runs the doctests and the key-type tests.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- `Advertisement`, `Category` and `Placement` implement the toolkit's `SoftDeletable`
  (`DELETED_AT = Some("deleted_at")`), which sluggable now requires of every `Sluggable` model.
- With `ulid-keys`, `AuthorId` is the toolkit's `LowerUlid`: author ULIDs are bound, stored and
  printed lower case, as PHP's `HasUlids` writes them, so the rows PHP wrote are found. An author
  key still reads in either case. Hosts with author rows an earlier build stored upper case lower
  them once (`update advertisements set author_id = lower(author_id)`).

### Added

- Port of `advertisements-for-laravel` 2.0: categories (tree), placements, advertisements with
  translatable names, localized slugs, money prices, author references and meta; the status
  lifecycle (create, update, publish, unpublish, expire, archive, soft delete, restore, force
  delete) with the PHP twin's events; scopes and placement / category / author filters.
- Geo targeting (countries, exclusions, radius) with the twin's match rules and settings, served
  through `targeted_in` or the `AdvertisementQuery` scopes.
- Impression and click tracking: the row and the atomic counter in one transaction, or buffered on
  the queue (`RecordAdvertisementEventJob`), with country and location stamping.
- Creatives through the media library (one bucket per placement plus a fallback bucket) rendered
  as a responsive image, else the `advertisements::text-ad` view; a swappable `CreativeRenderer`.
- `laravel advertisements:prune` (the PHP model's `Prunable`), factories, the recording
  `AdvertisementsFake`, and golden tests against the PHP twin's schema, targeting, text-ad and
  scenario fixtures.
