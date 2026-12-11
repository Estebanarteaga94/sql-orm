use sql_orm::prelude::*;

fn query(db: &impl DbContext) {
    let _ = sql!(db, (), "SELECT '\u{00e9}' AS [accent], @P1\nFROM sales.orders AS o WHERE o.id = @P2", 7_i64);
}

fn main() {}
