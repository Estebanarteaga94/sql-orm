use sql_orm::prelude::*;

#[derive(Entity, Clone, Debug)]
#[orm(table = "items")]
struct Item {
    #[orm(primary_key)]
    id: i64,
}

fn check(items: DbSet<Item>) {
    let _ = query! {
        from item: Item in (items.query());
        where item.missing == 1;
    };
}
fn main() {}
