//! Compare two entity mappings over the same rows, transaction and policy context.
use super::{Deleted, OrdersDb, Starts, Tenant, WithSubscriber};
use crate::nested_paths as wrapped;
use sql_orm::prelude::*;
use std::sync::{Arc, Mutex};

mod native {
    use super::*;

    #[derive(Entity, Clone)]
    #[orm(table = "api004_orders", tenant = Tenant, soft_delete = Deleted)]
    pub(super) struct Order {
        pub id: i64,
        #[orm(has_many(foreign_key = order_id))]
        pub lines: Vec<Line>,
    }

    #[derive(Entity, Clone)]
    #[orm(table = "api004_lines", tenant = Tenant, soft_delete = Deleted)]
    pub(super) struct Line {
        pub id: i64,
        #[orm(foreign_key(entity = Order, column = id))]
        pub order_id: i64,
        #[orm(foreign_key(entity = Product, column = id))]
        pub product_id: Option<i64>,
        #[orm(belongs_to(foreign_key = product_id))]
        pub product: Option<Product>,
    }

    #[derive(Entity, Clone)]
    #[orm(table = "api004_products", tenant = Tenant, soft_delete = Deleted)]
    pub(super) struct Product {
        pub id: i64,
        pub name: String,
        #[orm(foreign_key(entity = Product, column = id))]
        pub parent_id: Option<i64>,
        #[orm(has_many(foreign_key = parent_id))]
        pub children: Vec<Product>,
    }

    #[derive(DbContext)]
    pub(super) struct Db {
        pub orders: DbSet<Order>,
        pub lines: DbSet<Line>,
    }
}

async fn read<E, V>(
    query: DbSetQueryIncludes<E>,
    view: impl Fn(E) -> V,
) -> Result<(QueryInspection, Vec<String>, Vec<V>), OrmError>
where
    E: Entity + FromRow + SoftDeleteEntity + TenantScopedEntity,
{
    let plan = query.inspect(QueryTerminal::All)?;
    let statements = Arc::new(Mutex::new(Vec::new()));
    let rows = query
        .all()
        .with_subscriber(Starts::Statements(statements.clone()))
        .await?;
    let sql = std::mem::take(&mut *statements.lock().unwrap());
    Ok((plan, sql, rows.into_iter().map(view).collect()))
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ProductTree(i64, Vec<ProductTree>);

fn product_tree<T>(p: &T, id: fn(&T) -> i64, children: fn(&T) -> &[T]) -> ProductTree {
    let mut nodes: Vec<_> = children(p)
        .iter()
        .map(|child| product_tree(child, id, children))
        .collect();
    nodes.sort_unstable();
    ProductTree(id(p), nodes)
}

pub(super) async fn verify(tx: &OrdersDb) -> Result<(), OrmError> {
    let native_db = native::Db::from_shared_connection(tx.shared_connection());
    // The fourth edge now has a visible child plus children hidden by each policy.
    tx.raw_exec(
        "INSERT INTO dbo.api004_products VALUES
        (5,'leaf',1,7,NULL),(6,'other tenant',1,8,NULL),(7,'deleted',1,7,SYSUTCDATETIME())",
    )
    .execute()
    .await?;

    // Compile and execute the same expression for both concrete Rust field types.
    macro_rules! compare {
        (|$db:ident, $model:ident| $query:expr, $view:expr, $reads:expr) => {{
            let reference = {
                use wrapped as $model;
                let $db = tx;
                read($query, $view).await?
            };
            let result = {
                use native as $model;
                let $db = &native_db;
                read($query, $view).await?
            };
            assert_eq!(result, reference, "{}", stringify!($query));
            let (_, sql, rows) = result;
            assert_eq!(sql.len(), $reads, "{}", stringify!($query));
            rows
        }};
    }

    for joined in [false, true] {
        let rows = compare!(
            |db, m| {
                let query = db.lines.query().order_by(m::Line::id.asc());
                if joined {
                    query.include(m::Line::Product.joined())
                } else {
                    query.include(m::Line::Product)
                }
            },
            |line| (
                line.id,
                line.product.as_ref().map(|p| (p.id, p.name.clone()))
            ),
            if joined { 1 } else { 2 }
        );
        let expected: Vec<_> = (1..=12)
            .map(|id| {
                (
                    id,
                    match id {
                        1..=8 => Some((1, "shared".to_owned())),
                        12 => Some((2, "top".to_owned())),
                        _ => None, // null FK, deleted target and cross-tenant target
                    },
                )
            })
            .collect();
        assert_eq!(rows, expected);
    }

    let full = vec![(1, (1..=12).collect::<Vec<_>>()), (2, vec![])];
    for (joined, page, expected, reads) in [
        (false, None, &full[..], 2),
        (true, None, &full[..], 1),
        (true, Some(1), &full[..1], 2),
        (true, Some(2), &full[1..], 2),
        (true, Some(3), &full[..0], 1),
    ] {
        let rows = compare!(
            |db, m| {
                let query = db.orders.query().order_by(m::Order::id.asc());
                let graph = if joined {
                    query.include(m::Order::Lines.joined())
                } else {
                    query.include(m::Order::Lines)
                };
                match page {
                    Some(page) => graph.paginate(PageRequest::new(page, 1)),
                    None => graph,
                }
            },
            |order| {
                let mut ids: Vec<_> = order.lines.as_slice().iter().map(|line| line.id).collect();
                ids.sort_unstable();
                (order.id, ids)
            },
            reads
        );
        assert_eq!(rows, expected);
    }

    // Follow Lines -> Product -> Children -> Children, reusing Product at two levels.
    let deep = compare!(
        |db, m| db.orders.query().order_by(m::Order::id.asc()).include(
            m::Order::Lines
                .then(m::Line::Product)
                .then(m::Product::Children)
                .then(m::Product::Children)
        ),
        |order| {
            let mut lines: Vec<_> = order
                .lines
                .as_slice()
                .iter()
                .map(|line| {
                    let product = line
                        .product
                        .as_ref()
                        .map(|p| product_tree(p, |p| p.id, |p| p.children.as_slice()));
                    (line.id, product)
                })
                .collect();
            lines.sort_unstable();
            (order.id, lines)
        },
        5
    );
    let expected = (1..=12)
        .map(|id| {
            (
                id,
                match id {
                    1..=8 => Some(ProductTree(1, vec![ProductTree(5, vec![])])),
                    12 => Some(ProductTree(
                        2,
                        vec![ProductTree(1, vec![ProductTree(5, vec![])])],
                    )),
                    _ => None,
                },
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(deep, [(1, expected), (2, vec![])]);
    let other_tenant = compare!(
        |db, m| db
            .with_tenant(Tenant { tenant_id: 8 })
            .orders
            .query()
            .include(m::Order::Lines.then(m::Line::Product)),
        |order| {
            let lines: Vec<_> = order
                .lines
                .as_slice()
                .iter()
                .map(|l| (l.id, l.product.as_ref().map(|p| p.id)))
                .collect();
            (order.id, lines)
        },
        3
    );
    assert_eq!(other_tenant, [(3, vec![(15, Some(4))])]);
    tx.raw_exec("DELETE FROM dbo.api004_products WHERE id IN (5,6,7)")
        .execute()
        .await?;
    Ok(())
}
