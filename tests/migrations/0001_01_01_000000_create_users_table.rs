//! The host fixture: `users`, the authors of the PHP contract scenario.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.timestamps();
        })
        .await
}
