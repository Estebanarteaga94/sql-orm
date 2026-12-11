use sql_orm::prelude::*;

#[derive(FromRow)]
struct Id { id: i64 }

fn lookup(db: &impl DbContext, id: i64) -> RawQuery<Id> {
    sql!(db, Id, r#"SELECT o.id
        FROM sales.orders AS o WHERE o.id = @P1 AND o.customer_id = @P1"#, id + 1)
}

fn main() {}
