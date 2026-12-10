use sql_orm::prelude::*;

fn query(db: &impl DbContext) {
    let _ = sql!(db, (), r#"SELECT 'Bogotá 東京', o.erróneo
FROM sales.orders AS o"#);
}

fn main() {}
