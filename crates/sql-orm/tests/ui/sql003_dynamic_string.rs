use sql_orm::prelude::*;

fn query(db: &impl DbContext, statement: &str) {
    let _ = sql!(db, (), statement);
}

fn main() {}
