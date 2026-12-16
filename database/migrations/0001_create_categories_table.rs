//! Categories: a string slug (unique, trashed rows included), a translatable name, a parent and
//! soft deletes.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("categories", |table| {
            table.id();
            table.string("slug");
            table.unique(["slug"]).name("categories_slug_slug_unique");
            table.jsonb("name");
            table.foreign_id("parent_id").nullable().references("categories").null_on_delete();
            table.jsonb("meta").nullable();
            table.timestamps();
            table.soft_deletes();
        })
        .await
}
