//! Geo targeting: the rules, and the radius center as indexed-friendly columns.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("advertisements", |table| {
            table.after("meta", |table| {
                table.jsonb("targeting").nullable();
                table.decimal("target_latitude", 10, 7).nullable();
                table.decimal("target_longitude", 10, 7).nullable();
            });
        })
        .await
}
