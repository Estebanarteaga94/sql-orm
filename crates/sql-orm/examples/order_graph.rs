use sql_orm::prelude::*;

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_example_orders", schema = "dbo")]
struct Order {
    #[orm(primary_key, identity)]
    id: i64,
    title: String,
    #[orm(has_many(foreign_key = order_id))]
    lines: Vec<Line>,
}

#[derive(Entity, Debug, Clone, PartialEq)]
#[orm(table = "sql_orm_example_lines", schema = "dbo")]
struct Line {
    #[orm(primary_key, identity)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
    title: String,
}

#[derive(Insertable)]
#[orm(entity = Order)]
struct NewOrder {
    title: String,
    #[orm(relation = Order::Lines)]
    lines: Vec<NewLine>,
}

#[derive(Insertable)]
#[orm(entity = Line)]
struct NewLine {
    title: String,
}

#[derive(DbContext)]
struct OrdersDb {
    orders: DbSet<Order>,
    lines: DbSet<Line>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let connection = std::env::var("SQL_ORM_TEST_CONNECTION_STRING")?;
    let db = OrdersDb::connect(&connection).await?;
    db.transaction(|tx| async move {
        tx.raw_exec("CREATE TABLE dbo.sql_orm_example_orders (
                id bigint IDENTITY PRIMARY KEY, title nvarchar(100) NOT NULL);
            CREATE TABLE dbo.sql_orm_example_lines (
                id bigint IDENTITY PRIMARY KEY, order_id bigint NOT NULL REFERENCES dbo.sql_orm_example_orders(id),
                title nvarchar(100) NOT NULL);").execute().await?;

        write_and_edit(&tx).await?;
        tx.raw_exec("DROP TABLE dbo.sql_orm_example_lines; DROP TABLE dbo.sql_orm_example_orders;").execute().await?;
        Ok(())
    }).await?;
    Ok(())
}

async fn write_and_edit(db: &OrdersDb) -> Result<(), OrmError> {
    let inserted = db
        .orders
        .insert(NewOrder {
            title: "Immediate".into(),
            lines: ["visible", "hidden"]
                .map(|title| NewLine {
                    title: title.into(),
                })
                .into(),
        })
        .await?;
    assert!(inserted.id > 0);
    assert!(
        inserted
            .lines
            .iter()
            .all(|line| line.order_id == inserted.id)
    );

    let pending = db.orders.add_tracked(Order {
        id: 0,
        title: "Deferred".into(),
        lines: vec![Line {
            id: 0,
            order_id: 0,
            title: "pending".into(),
        }],
    });
    assert_eq!(db.save_changes().await?, 2);
    assert_eq!(pending.lines[0].order_id, pending.id);

    let mut order = db
        .orders
        .query()
        .filter(Order::id.eq(inserted.id))
        .include(Order::Lines)
        .filter_included(Line::title.aliased("lines").eq("visible".to_owned()))
        .first_tracked()
        .await?
        .expect("inserted order");
    assert_eq!(order.lines.len(), 1);
    order.lines[0].title = "updated".into();
    assert_eq!(db.save_changes().await?, 1);

    let mut removed = db
        .lines
        .find_tracked(order.lines[0].id)
        .await?
        .expect("loaded line");
    db.lines.remove_tracked(&mut removed);
    order.lines.clear();
    assert_eq!(db.save_changes().await?, 1);
    let remaining = db
        .lines
        .query()
        .filter(Line::order_id.eq(order.id))
        .all()
        .await?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].title, "hidden");

    Ok(())
}
