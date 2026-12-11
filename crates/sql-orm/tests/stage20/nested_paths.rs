use super::{Arc, AtomicUsize, Ordering, Starts, WithSubscriber};
use sql_orm::prelude::*;

#[derive(TenantContext)]
struct Tenant {
    tenant_id: i64,
}

#[derive(SoftDeleteFields)]
#[allow(dead_code)]
struct Deleted {
    #[orm(deleted_at)]
    #[orm(sql_type = "datetime2")]
    deleted_at: Option<String>,
}

#[derive(Entity, Debug, Clone)]
#[orm(table = "api004_orders", tenant = Tenant, soft_delete = Deleted)]
struct Order {
    #[orm(primary_key)]
    id: i64,
    #[orm(has_many(Line, foreign_key = order_id))]
    lines: Collection<Line>,
    #[orm(has_many(Payment, foreign_key = order_id))]
    payments: Collection<Payment>,
}
#[derive(Entity, Debug, Clone)]
#[orm(table = "api004_lines", tenant = Tenant, soft_delete = Deleted)]
struct Line {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
    #[orm(foreign_key(entity = Product, column = id))]
    product_id: Option<i64>,
    #[orm(belongs_to(Product, foreign_key = product_id))]
    product: Navigation<Product>,
}
#[derive(Entity, Debug, Clone)]
#[orm(table = "api004_products", tenant = Tenant, soft_delete = Deleted)]
struct Product {
    #[orm(primary_key)]
    id: i64,
    name: String,
    #[orm(foreign_key(entity = Product, column = id))]
    parent_id: Option<i64>,
    #[orm(has_many(Product, foreign_key = parent_id))]
    children: Collection<Product>,
}
#[derive(Entity, Debug, Clone)]
#[orm(table = "api004_payments", tenant = Tenant, soft_delete = Deleted)]
struct Payment {
    #[orm(primary_key)]
    id: i64,
    #[orm(foreign_key(entity = Order, column = id))]
    order_id: i64,
}

#[derive(DbContext)]
struct OrdersDb {
    orders: DbSet<Order>,
    products: DbSet<Product>,
}

pub(super) async fn verify(connection: &str) -> Result<(), OrmError> {
    let db = OrdersDb::connect_with_options(
        connection,
        MssqlOperationalOptions::new().with_tracing(MssqlTracingOptions::enabled()),
    )
    .await?
    .with_tenant(Tenant { tenant_id: 7 });
    db.transaction(check_graph).await
}

async fn check_graph(tx: OrdersDb) -> Result<(), OrmError> {
    tx.raw_exec("CREATE TABLE dbo.api004_orders(id bigint PRIMARY KEY,tenant_id bigint,deleted_at datetime2);
            CREATE TABLE dbo.api004_lines(id bigint PRIMARY KEY,order_id bigint,product_id bigint,tenant_id bigint,deleted_at datetime2);
            CREATE TABLE dbo.api004_products(id bigint PRIMARY KEY,name nvarchar(40),parent_id bigint,tenant_id bigint,deleted_at datetime2);
            CREATE TABLE dbo.api004_payments(id bigint PRIMARY KEY,order_id bigint,tenant_id bigint,deleted_at datetime2);").execute().await?;
    tx.raw_exec("INSERT INTO dbo.api004_orders VALUES(1,7,NULL),(2,7,NULL),(3,8,NULL),(4,7,SYSUTCDATETIME());
            INSERT INTO dbo.api004_products VALUES(1,'shared',2,7,NULL),(2,'top',NULL,7,NULL),(3,'hidden',NULL,7,SYSUTCDATETIME()),(4,'other',NULL,8,NULL);
            INSERT INTO dbo.api004_lines VALUES(1,1,1,7,NULL),(2,1,1,7,NULL),(3,1,1,7,NULL),(4,1,1,7,NULL),(5,1,1,7,NULL),(6,1,1,7,NULL),
               (7,1,1,7,NULL),(8,1,1,7,NULL),(9,1,NULL,7,NULL),(10,1,3,7,NULL),(11,1,4,7,NULL),(12,1,2,7,NULL),
               (13,1,1,8,NULL),(14,1,1,7,SYSUTCDATETIME()),(15,3,4,8,NULL);
            INSERT INTO dbo.api004_payments VALUES(1,1,7,NULL),(2,1,7,NULL),(3,1,8,NULL),(4,1,7,SYSUTCDATETIME());").execute().await?;

    let o = Order::fields();
    let l = Line::fields();
    let p = Product::fields();
    let plan = |path| tx.orders.query().include(path).inspect(QueryTerminal::All);
    assert_eq!(plan(Order::Lines)?, plan(o.lines)?);
    let joined = tx
        .orders
        .query()
        .include(Order::Lines.joined().max_joined_rows(13))
        .include(o.payments.joined().max_joined_rows(3))
        .order_by(o.id.asc());
    assert!(joined.inspect(QueryTerminal::All)?.batches.is_empty());
    let reads = Arc::new(AtomicUsize::new(0));
    let rows = joined
        .clone()
        .all()
        .with_subscriber(Starts::Count(reads.clone()))
        .await?;
    assert_eq!(reads.swap(0, Ordering::Relaxed), 1);
    assert_eq!(
        (
            rows.len(),
            rows[0].lines.as_slice().len(),
            rows[0].payments.as_slice().len()
        ),
        (2, 12, 2)
    );
    assert!(rows[1].lines.as_slice().is_empty());
    assert_eq!(
        joined
            .clone()
            .filter(l.id.aliased("lines").gt(0))
            .count()
            .await?,
        1
    );
    let window = joined
        .clone()
        .filter(l.id.aliased("lines").eq(1))
        .paginate(PageRequest::new(1, 1));
    assert_eq!(window.inspect(QueryTerminal::All)?.batches.len(), 2);
    let page = window.all().await?;
    assert_eq!((page.len(), page[0].lines.as_slice().len()), (1, 12));
    let overflow = tx
        .orders
        .query()
        .include(o.lines.joined().max_joined_rows(100))
        .include(o.payments.joined().max_joined_rows(2))
        .all()
        .await
        .unwrap_err();
    assert!(overflow.message().contains("payments"), "{overflow}");
    let mixed = tx
        .orders
        .query()
        .include(o.payments)
        .include(o.lines.joined().max_joined_rows(13))
        .filter(l.id.aliased("lines").eq(1));
    assert_eq!(mixed.inspect(QueryTerminal::All)?.batches.len(), 1);
    let rows = mixed
        .all()
        .with_subscriber(Starts::Count(reads.clone()))
        .await?;
    assert_eq!(reads.load(Ordering::Relaxed), 2);
    assert_eq!(
        (
            rows.len(),
            rows[0].lines.as_slice().len(),
            rows[0].payments.as_slice().len()
        ),
        (1, 1, 2)
    );

    let path = Order::Lines.then(Line::Product);
    let inspected = tx
        .orders
        .query_with(sql_orm::query::SelectQuery::from_entity_as::<Order>("r"))
        .include(path)
        .order_by(o.id.aliased("r").asc());
    let plan = inspected.inspect(QueryTerminal::All)?;
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let loaded = inspected
        .all()
        .with_subscriber(Starts::Statements(observed.clone()))
        .await?;
    assert_eq!(loaded.len(), 2);
    let lines = &plan.batches[0];
    let products = &lines.children[0];
    let expand_batch = |batch: &sql_orm::BatchInspection, keys: usize| {
        let slot = batch.one_key.parameter_types.len();
        let slots = (slot..slot + keys)
            .map(|i| format!("@P{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        batch
            .one_key
            .sql
            .replace(&format!(" IN (@P{slot})"), &format!(" IN ({slots})"))
    };
    assert_eq!(
        *observed.lock().unwrap(),
        [
            plan.root.sql,
            expand_batch(lines, loaded.len()),
            expand_batch(
                products,
                loaded.iter().map(|o| o.lines.as_slice().len()).sum()
            ),
        ]
    );

    let mut tracked = tx.products.find_tracked(1_i64).await?.unwrap();
    tracked.current_mut().name = "edited".to_owned();
    let calls = Arc::new(AtomicUsize::new(0));
    let base = tx
        .orders
        .query()
        .include(o.lines)
        .include(path)
        .include(path)
        .include(o.payments);
    let orders = base
        .clone()
        .where_has_path(path, p.name.eq("shared"))?
        .order_by(o.id.asc())
        .paginate(PageRequest::new(1, 1))
        .all()
        .with_subscriber(Starts::Count(calls.clone()))
        .await?;
    assert_eq!(calls.swap(0, Ordering::Relaxed), 4);
    let qualifying = query! {
        from o: Order in (tx.orders.query());
        where exists o.lines.product as product (product.name == "shared");
    };
    assert!(qualifying.clone().exists().await?);
    assert_eq!(
        qualifying.count().await?,
        tx.orders
            .query()
            .where_has_path(path, p.name.eq("shared"))?
            .count()
            .await?
    );
    let from_macro = query! {
        from o: Order in (tx.orders.query());
        include o.lines.product, o.payments;
        where exists o.lines.product as product (product.name == "shared");
        order by o.id asc;
        page 1 size 1;
    }
    .all()
    .with_subscriber(Starts::Count(calls.clone()))
    .await?;
    assert_eq!(calls.swap(0, Ordering::Relaxed), 4);
    let contents = |rows: &[Order]| {
        rows.iter()
            .map(|o| {
                (
                    o.id,
                    o.lines
                        .as_slice()
                        .iter()
                        .map(|l| (l.id, l.product.as_ref().map(|p| p.id)))
                        .collect::<Vec<_>>(),
                    o.payments
                        .as_slice()
                        .iter()
                        .map(|p| p.id)
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(contents(&orders), contents(&from_macro));
    assert_eq!(orders.len(), 1);
    let order = &orders[0];
    assert_eq!(order.id, 1);
    assert_eq!(order.lines.as_slice().len(), 12);
    assert_eq!(order.payments.as_slice().len(), 2);
    for line in order.lines.as_slice() {
        let name = line.product.as_ref().map(|p| p.name.as_str());
        match line.id {
            1..=8 => assert_eq!(name, Some("edited")),
            9..=11 => assert_eq!(name, None),
            12 => assert_eq!(name, Some("top")),
            _ => panic!("unexpected visible line"),
        }
    }
    let filtered = tx
        .orders
        .query()
        .include(path)
        .filter_included(p.id.aliased("product").eq(2))
        .filter(o.id.eq(1))
        .first()
        .await?
        .unwrap();
    assert_eq!(filtered.lines.as_slice().len(), 12);
    assert_eq!(
        filtered
            .lines
            .as_slice()
            .iter()
            .filter(|line| line.product.as_ref().is_some())
            .count(),
        1
    );
    let empty = base
        .clone()
        .filter(o.id.eq(2))
        .first()
        .with_subscriber(Starts::Count(calls.clone()))
        .await?
        .unwrap();
    assert!(empty.lines.as_slice().is_empty());
    assert_eq!(calls.swap(0, Ordering::Relaxed), 3);
    let deep = tx
        .orders
        .query()
        .include(path.then(p.children))
        .filter(o.id.eq(1))
        .first()
        .await?
        .unwrap();
    let product = deep
        .lines
        .as_slice()
        .iter()
        .find(|l| l.id == 12)
        .unwrap()
        .product
        .as_ref()
        .unwrap();
    assert_eq!(product.children.as_slice().len(), 1);
    assert_eq!(product.children.as_slice()[0].name, "edited");

    #[derive(Debug, FromRow)]
    struct ProductTotal {
        total: Option<i64>,
    }
    let sum = p.id.aliased("product").sum_expr();
    let totals = tx
        .orders
        .query()
        .composed()
        .group_by(o.id)
        .select_as::<ProductTotal>(sum.as_("total"))
        .left_join_relation(path)
        .order_by(AggregateExpr::group_key(o.id).asc())
        .all()
        .await?;
    assert_eq!(
        totals.into_iter().map(|row| row.total).collect::<Vec<_>>(),
        [Some(10), None]
    );

    let active_products = tx
        .orders
        .query()
        .composed()
        .filter(p.id.aliased("product").gt(0))
        .group_by(o.id)
        .left_join_relation(path)
        .select_as::<ProductTotal>(sum.as_("total"))
        .all()
        .await?;
    assert_eq!(active_products.len(), 1);
    assert_eq!(active_products[0].total, Some(10));
    let joined = tx.orders.query().left_join_relation(path)?;
    let joined_graph = joined
        .clone()
        .include(path)
        .filter(o.id.eq(1))
        .first()
        .await?
        .unwrap();
    assert_eq!(joined_graph.lines.as_slice().len(), 12);
    assert_eq!(joined.clone().count().await?, 13);
    assert_eq!(
        joined
            .filter(p.id.aliased("product").is_in([3, 4]))
            .count()
            .await?,
        0
    );
    assert_eq!(
        tx.orders.query().inner_join_relation(path)?.count().await?,
        9
    );
    let hierarchy = p
        .children
        .aliased("manager")
        .then(p.children.aliased("director"));
    assert_eq!(
        tx.products
            .query()
            .left_join_relation(hierarchy)?
            .count()
            .await?,
        2
    );
    let other = tx
        .with_tenant(Tenant { tenant_id: 8 })
        .orders
        .query()
        .include(path)
        .all()
        .await?;
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].id, 3);
    assert_eq!(other[0].lines.as_slice()[0].product.as_ref().unwrap().id, 4);

    // A mapping failure in the final batch must reach the caller even when earlier reads succeeded.
    tx.raw_exec("UPDATE dbo.api004_products SET name=NULL WHERE id=2")
        .execute()
        .await?;
    let error = base
        .filter(o.id.eq(1))
        .all()
        .with_subscriber(Starts::Count(calls.clone()))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), sql_orm::core::OrmErrorKind::Mapping);
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    tx.raw_exec(
        "DROP TABLE dbo.api004_payments,dbo.api004_lines,dbo.api004_products,dbo.api004_orders",
    )
    .execute()
    .await?;
    Ok(())
}
