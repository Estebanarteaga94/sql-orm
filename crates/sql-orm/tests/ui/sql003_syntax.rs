use sql_orm::prelude::*;

fn query(db: &impl DbContext) {
    let _ = sql!(db, (), "SELECT id\nFROM sales.orders\nWHERE id =");
}

fn main() {}
