//! The key type of the author columns (the PHP twin's `advertisements.key_type`), chosen at build
//! time because a model's field types can't follow runtime config.

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

/// The key of an author as the `author_id` column stores it: an integer, or a ULID / UUID with
/// the `ulid-keys` / `uuid-keys` feature (`ADVERTISEMENTS_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type AuthorId = i64;
/// The key of an author (the `ulid-keys` feature): stored, bound and printed lower case, as PHP's
/// `HasUlids` writes it; read in either case.
#[cfg(feature = "ulid-keys")]
pub type AuthorId = laravel::str::Ulid;
/// The key of an author (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type AuthorId = laravel::str::Uuid;

/// The author key type this build stores (`bigint`, `ulid` or `uuid`).
#[must_use]
pub const fn author_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The key type in an error message: `integer`, `ULID` or `UUID`.
#[must_use]
pub(crate) const fn described() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ULID"
    } else if cfg!(feature = "uuid-keys") {
        "UUID"
    } else {
        "integer"
    }
}

/// `author`'s key as this build stores it, when it fits: an integer key only in its canonical
/// form (`"7"`, never `"07"`), so one row never answers to many spellings.
#[must_use]
pub(crate) fn parse(author: &ModelRef) -> Option<AuthorId> {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        author.int_key()
    }
    // One case only: a mixed-case ULID is another key (`Ulid` itself reads any case).
    #[cfg(feature = "ulid-keys")]
    {
        match &author.id {
            RefKey::String(key) => package_toolkit_for_rust_laravel::ulid::parse_one_case(key),
            RefKey::Int(_) => None,
        }
    }
    #[cfg(feature = "uuid-keys")]
    {
        match &author.id {
            RefKey::String(key) => key.parse().ok(),
            RefKey::Int(_) => None,
        }
    }
}

/// A stored key as the reference key an author carries.
#[must_use]
pub(crate) fn to_ref(id: AuthorId) -> RefKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        RefKey::Int(id)
    }
    #[cfg(any(feature = "ulid-keys", feature = "uuid-keys"))]
    {
        RefKey::String(id.to_string())
    }
}

#[cfg(all(test, not(any(feature = "ulid-keys", feature = "uuid-keys"))))]
mod tests {
    use super::*;

    #[test]
    fn integer_keys_are_canonical() {
        let author = |key: RefKey| ModelRef::new("user", key);
        assert_eq!(parse(&author(RefKey::String("5".into()))), Some(5));
        for padded in ["05", "+5", " 5", "abc", "-5"] {
            assert_eq!(parse(&author(RefKey::String(padded.into()))), None, "{padded:?}");
        }
        assert_eq!(parse(&author(RefKey::Int(7))), Some(7));
        assert_eq!(to_ref(9), RefKey::Int(9));
        assert_eq!((author_key_type(), described()), ("bigint", "integer"));
    }
}
