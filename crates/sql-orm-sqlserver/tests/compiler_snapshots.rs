use insta::assert_snapshot;
use sql_orm_core::{
    Changeset, ColumnMetadata, ColumnValue, Entity, EntityColumn, EntityMetadata, IdentityMetadata,
    Insertable, PrimaryKeyMetadata, SqlServerType, SqlValue,
};
use sql_orm_query::{
    AggregateExpr, AggregateOrderBy, AggregatePredicate, AggregateProjection, AggregateQuery,
    CountQuery, DeleteQuery, ExistsQuery, Expr, InsertQuery, OrderBy, Pagination, Predicate,
    SelectQuery, SortDirection, TableRef, UpdateQuery,
};
use sql_orm_sqlserver::SqlServerCompiler;

#[allow(dead_code)]
struct Customer;

#[allow(dead_code)]
struct Order;

static CUSTOMER_COLUMNS: [ColumnMetadata; 4] = [
    ColumnMetadata {
        rust_field: "id",
        column_name: "id",
        renamed_from: None,
        sql_type: SqlServerType::BigInt,
        nullable: false,
        primary_key: true,
        identity: Some(IdentityMetadata::new(1, 1)),
        default_sql: None,
        computed_sql: None,
        rowversion: false,
        insertable: false,
        updatable: false,
        max_length: None,
        precision: None,
        scale: None,
    },
    ColumnMetadata {
        rust_field: "email",
        column_name: "email",
        renamed_from: None,
        sql_type: SqlServerType::NVarChar,
        nullable: false,
        primary_key: false,
        identity: None,
        default_sql: None,
        computed_sql: None,
        rowversion: false,
        insertable: true,
        updatable: true,
        max_length: Some(160),
        precision: None,
        scale: None,
    },
    ColumnMetadata {
        rust_field: "active",
        column_name: "active",
        renamed_from: None,
        sql_type: SqlServerType::Bit,
        nullable: false,
        primary_key: false,
        identity: None,
        default_sql: Some("1"),
        computed_sql: None,
        rowversion: false,
        insertable: true,
        updatable: true,
        max_length: None,
        precision: None,
        scale: None,
    },
    ColumnMetadata {
        rust_field: "created_at",
        column_name: "created_at",
        renamed_from: None,
        sql_type: SqlServerType::DateTime2,
        nullable: false,
        primary_key: false,
        identity: None,
        default_sql: Some("SYSUTCDATETIME()"),
        computed_sql: None,
        rowversion: false,
        insertable: true,
        updatable: true,
        max_length: None,
        precision: None,
        scale: None,
    },
];

static CUSTOMER_METADATA: EntityMetadata = EntityMetadata {
    rust_name: "Customer",
    schema: "sales",
    table: "customers",
    renamed_from: None,
    columns: &CUSTOMER_COLUMNS,
    primary_key: PrimaryKeyMetadata::new(Some("pk_customers"), &["id"]),
    indexes: &[],
    foreign_keys: &[],
    navigations: &[],
};

impl Entity for Customer {
    fn metadata() -> &'static EntityMetadata {
        &CUSTOMER_METADATA
    }
}

static ORDER_COLUMNS: [ColumnMetadata; 3] = [
    ColumnMetadata {
        rust_field: "id",
        column_name: "id",
        renamed_from: None,
        sql_type: SqlServerType::BigInt,
        nullable: false,
        primary_key: true,
        identity: Some(IdentityMetadata::new(1, 1)),
        default_sql: None,
        computed_sql: None,
        rowversion: false,
        insertable: false,
        updatable: false,
        max_length: None,
        precision: None,
        scale: None,
    },
    ColumnMetadata {
        rust_field: "customer_id",
        column_name: "customer_id",
        renamed_from: None,
        sql_type: SqlServerType::BigInt,
        nullable: false,
        primary_key: false,
        identity: None,
        default_sql: None,
        computed_sql: None,
        rowversion: false,
        insertable: true,
        updatable: true,
        max_length: None,
        precision: None,
        scale: None,
    },
    ColumnMetadata {
        rust_field: "total_cents",
        column_name: "total_cents",
        renamed_from: None,
        sql_type: SqlServerType::BigInt,
        nullable: false,
        primary_key: false,
        identity: None,
        default_sql: None,
        computed_sql: None,
        rowversion: false,
        insertable: true,
        updatable: true,
        max_length: None,
        precision: None,
        scale: None,
    },
];

static ORDER_METADATA: EntityMetadata = EntityMetadata {
    rust_name: "Order",
    schema: "sales",
    table: "orders",
    renamed_from: None,
    columns: &ORDER_COLUMNS,
    primary_key: PrimaryKeyMetadata::new(Some("pk_orders"), &["id"]),
    indexes: &[],
    foreign_keys: &[],
    navigations: &[],
};

impl Entity for Order {
    fn metadata() -> &'static EntityMetadata {
        &ORDER_METADATA
    }
}

#[allow(non_upper_case_globals)]
impl Customer {
    const id: EntityColumn<Customer> = EntityColumn::new("id", "id");
    const email: EntityColumn<Customer> = EntityColumn::new("email", "email");
    const active: EntityColumn<Customer> = EntityColumn::new("active", "active");
    const created_at: EntityColumn<Customer> = EntityColumn::new("created_at", "created_at");
}

#[allow(non_upper_case_globals)]
impl Order {
    const customer_id: EntityColumn<Order> = EntityColumn::new("customer_id", "customer_id");
    const total_cents: EntityColumn<Order> = EntityColumn::new("total_cents", "total_cents");
}

struct NewCustomer {
    email: String,
    active: bool,
}

impl Insertable<Customer> for NewCustomer {
    fn values(&self) -> Vec<ColumnValue> {
        vec![
            ColumnValue::new("email", SqlValue::String(self.email.clone())),
            ColumnValue::new("active", SqlValue::Bool(self.active)),
        ]
    }
}

struct UpdateCustomer {
    email: Option<String>,
    active: Option<bool>,
}

impl Changeset<Customer> for UpdateCustomer {
    fn changes(&self) -> Vec<ColumnValue> {
        let mut changes = Vec::new();

        if let Some(email) = &self.email {
            changes.push(ColumnValue::new("email", SqlValue::String(email.clone())));
        }

        if let Some(active) = self.active {
            changes.push(ColumnValue::new("active", SqlValue::Bool(active)));
        }

        changes
    }
}

#[test]
fn snapshots_compiled_select_sql_and_params() {
    let query = SelectQuery::from_entity::<Customer>()
        .select(vec![Expr::from(Customer::id), Expr::from(Customer::email)])
        .filter(Predicate::eq(
            Expr::from(Customer::active),
            Expr::value(SqlValue::Bool(true)),
        ))
        .filter(Predicate::like(
            Expr::from(Customer::email),
            Expr::value(SqlValue::String("%@example.com".to_string())),
        ))
        .order_by(OrderBy::desc(Customer::created_at))
        .paginate(Pagination::page(2, 20));

    let compiled = SqlServerCompiler::compile_select(&query).unwrap();

    assert_snapshot!("compiled_select", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_joined_select_sql_and_params() {
    let query = SelectQuery::from_entity::<Customer>()
        .select(vec![
            Expr::from(Customer::email),
            Expr::from(Order::total_cents),
        ])
        .inner_join::<Order>(Predicate::eq(
            Expr::from(Customer::id),
            Expr::from(Order::customer_id),
        ))
        .filter(Predicate::gte(
            Expr::from(Order::total_cents),
            Expr::value(SqlValue::I64(5000)),
        ))
        .order_by(OrderBy::desc(Order::total_cents))
        .paginate(Pagination::page(2, 10));

    let compiled = SqlServerCompiler::compile_select(&query).unwrap();

    assert_snapshot!("compiled_select_with_join", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_aliased_joined_select_sql_and_params() {
    let query = SelectQuery::from_entity_as::<Customer>("c")
        .select(vec![
            Expr::column_as(Customer::email, "c"),
            Expr::column_as(Order::total_cents, "created_orders"),
        ])
        .inner_join_as::<Order>(
            "created_orders",
            Predicate::eq(
                Expr::column_as(Customer::id, "c"),
                Expr::column_as(Order::customer_id, "created_orders"),
            ),
        )
        .left_join_as::<Order>(
            "completed_orders",
            Predicate::gte(
                Expr::column_as(Order::total_cents, "completed_orders"),
                Expr::value(SqlValue::I64(5000)),
            ),
        )
        .filter(Predicate::gt(
            Expr::column_as(Order::total_cents, "created_orders"),
            Expr::value(SqlValue::I64(1000)),
        ))
        .order_by(OrderBy::new(
            TableRef::for_entity_as::<Order>("completed_orders"),
            "total_cents",
            SortDirection::Desc,
        ))
        .paginate(Pagination::page(1, 10));

    let compiled = SqlServerCompiler::compile_select(&query).unwrap();

    assert_snapshot!("compiled_select_with_aliases", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_insert_sql_and_params() {
    let query = InsertQuery::for_entity::<Customer, _>(&NewCustomer {
        email: "ana@example.com".to_string(),
        active: true,
    });

    let compiled = SqlServerCompiler::compile_insert(&query).unwrap();

    assert_snapshot!("compiled_insert", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_update_sql_and_params() {
    let query = UpdateQuery::for_entity::<Customer, _>(&UpdateCustomer {
        email: Some("ana.maria@example.com".to_string()),
        active: Some(false),
    })
    .filter(Predicate::eq(
        Expr::from(Customer::id),
        Expr::value(SqlValue::I64(7)),
    ));

    let compiled = SqlServerCompiler::compile_update(&query).unwrap();

    assert_snapshot!("compiled_update", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_delete_sql_and_params() {
    let query = DeleteQuery::from_entity::<Customer>().filter(Predicate::eq(
        Expr::from(Customer::id),
        Expr::value(SqlValue::I64(7)),
    ));

    let compiled = SqlServerCompiler::compile_delete(&query).unwrap();

    assert_snapshot!("compiled_delete", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_count_sql_and_params() {
    let query = CountQuery::from_entity::<Customer>().filter(Predicate::eq(
        Expr::from(Customer::active),
        Expr::value(SqlValue::Bool(true)),
    ));

    let compiled = SqlServerCompiler::compile_count(&query).unwrap();

    assert_snapshot!("compiled_count", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_aggregate_count_sql_and_params() {
    let query = AggregateQuery::from_entity::<Customer>()
        .project(vec![AggregateProjection::count_as("count")])
        .filter(Predicate::eq(
            Expr::from(Customer::active),
            Expr::value(SqlValue::Bool(true)),
        ))
        .filter(Predicate::gte(
            Expr::from(Customer::created_at),
            Expr::value(SqlValue::String("2026-01-01T00:00:00".to_string())),
        ));

    let compiled = SqlServerCompiler::compile_aggregate(&query).unwrap();

    assert_snapshot!("compiled_aggregate_count", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_exists_with_join_sql_and_params() {
    let query = ExistsQuery::from_entity::<Customer>()
        .inner_join::<Order>(Predicate::eq(
            Expr::from(Customer::id),
            Expr::from(Order::customer_id),
        ))
        .filter(Predicate::eq(
            Expr::from(Customer::active),
            Expr::value(SqlValue::Bool(true)),
        ))
        .filter(Predicate::gt(
            Expr::from(Order::total_cents),
            Expr::value(SqlValue::I64(5000)),
        ));

    let compiled = SqlServerCompiler::compile_exists(&query).unwrap();

    assert_snapshot!("compiled_exists_with_join", render_snapshot(&compiled));
}

#[test]
fn snapshots_compiled_scalar_aggregates_with_join_sql_and_params() {
    let query = AggregateQuery::from_entity::<Customer>()
        .inner_join::<Order>(Predicate::eq(
            Expr::from(Customer::id),
            Expr::from(Order::customer_id),
        ))
        .project(vec![
            AggregateProjection::sum_as(Order::total_cents, "sum_cents"),
            AggregateProjection::avg_as(Order::total_cents, "avg_cents"),
            AggregateProjection::min_as(Order::total_cents, "min_cents"),
            AggregateProjection::max_as(Order::total_cents, "max_cents"),
        ])
        .filter(Predicate::eq(
            Expr::from(Customer::active),
            Expr::value(SqlValue::Bool(true)),
        ))
        .filter(Predicate::gte(
            Expr::from(Order::total_cents),
            Expr::value(SqlValue::I64(1000)),
        ));

    let compiled = SqlServerCompiler::compile_aggregate(&query).unwrap();

    assert_snapshot!(
        "compiled_scalar_aggregates_with_join",
        render_snapshot(&compiled)
    );
}

#[test]
fn snapshots_compiled_grouped_aggregate_with_having_join_and_params() {
    let query = AggregateQuery::from_entity_as::<Customer>("c")
        .inner_join_as::<Order>(
            "o",
            Predicate::eq(
                Expr::column_as(Customer::id, "c"),
                Expr::column_as(Order::customer_id, "o"),
            ),
        )
        .filter(Predicate::eq(
            Expr::column_as(Customer::active, "c"),
            Expr::value(SqlValue::Bool(true)),
        ))
        .filter(Predicate::gte(
            Expr::column_as(Order::total_cents, "o"),
            Expr::value(SqlValue::I64(1000)),
        ))
        .group_by(vec![Expr::column_as(Order::customer_id, "o")])
        .project(vec![
            AggregateProjection::group_key_as(
                Expr::column_as(Order::customer_id, "o"),
                "customer_id",
            ),
            AggregateProjection::count_as("order_count"),
            AggregateProjection::sum_as(Expr::column_as(Order::total_cents, "o"), "sum_cents"),
            AggregateProjection::avg_as(Expr::column_as(Order::total_cents, "o"), "avg_cents"),
            AggregateProjection::min_as(Expr::column_as(Order::total_cents, "o"), "min_cents"),
            AggregateProjection::max_as(Expr::column_as(Order::total_cents, "o"), "max_cents"),
        ])
        .having(AggregatePredicate::gt(
            AggregateExpr::count_all(),
            Expr::value(SqlValue::I64(1)),
        ))
        .having(AggregatePredicate::gte(
            AggregateExpr::sum(Expr::column_as(Order::total_cents, "o")),
            Expr::value(SqlValue::I64(10_000)),
        ))
        .order_by(AggregateOrderBy::desc(AggregateExpr::sum(Expr::column_as(
            Order::total_cents,
            "o",
        ))))
        .paginate(Pagination::page(2, 25));

    let compiled = SqlServerCompiler::compile_aggregate(&query).unwrap();

    assert_snapshot!(
        "compiled_grouped_aggregate_with_having_join_and_params",
        render_snapshot(&compiled)
    );
}

fn render_snapshot(compiled: &sql_orm_query::CompiledQuery) -> String {
    let params = compiled
        .params
        .iter()
        .enumerate()
        .map(|(index, value)| format!("{}: {}", index + 1, render_sql_value(value)))
        .collect::<Vec<_>>();

    if params.is_empty() {
        format!("SQL: {}\nParams:\n<none>", compiled.sql)
    } else {
        format!("SQL: {}\nParams:\n{}", compiled.sql, params.join("\n"))
    }
}

fn render_sql_value(value: &SqlValue) -> String {
    match value {
        SqlValue::Null => "Null".to_string(),
        SqlValue::TypedNull(sql_type) => format!("TypedNull({sql_type:?})"),
        SqlValue::Bool(value) => format!("Bool({value})"),
        SqlValue::I32(value) => format!("I32({value})"),
        SqlValue::I64(value) => format!("I64({value})"),
        SqlValue::F64(value) => format!("F64({value})"),
        SqlValue::String(value) => format!("String({value:?})"),
        SqlValue::Bytes(value) => format!("Bytes({value:?})"),
        SqlValue::Uuid(value) => format!("Uuid({value})"),
        SqlValue::Decimal(value) => format!("Decimal({value})"),
        SqlValue::Date(value) => format!("Date({value})"),
        SqlValue::Time(value) => format!("Time({value})"),
        SqlValue::DateTime(value) => format!("DateTime({value})"),
        SqlValue::DateTimeOffset(value) => format!("DateTimeOffset({value})"),
    }
}

#[test]
fn qry004_rejects_unbound_sources_in_reads() {
    let foreign = Expr::from(Order::customer_id);
    let predicate = Predicate::eq(foreign.clone(), Expr::value(SqlValue::I64(7461)));
    let root = SelectQuery::from_entity::<Customer>();
    let missing_alias = Expr::column_as(Customer::email, "missing");
    for query in [
        root.clone().filter(predicate.clone()),
        root.clone()
            .select([sql_orm_query::SelectProjection::expr_as(
                missing_alias,
                "email",
            )]),
        root.clone().order_by(OrderBy::desc(Order::customer_id)),
    ] {
        let error = SqlServerCompiler::compile_select(&query).unwrap_err();
        assert!(error.message().contains("outside the query scope"));
        assert!(!error.message().contains("7461"));
    }
    let count = CountQuery::from_entity::<Customer>().filter(predicate.clone());
    assert!(SqlServerCompiler::compile_count(&count).is_err());
    let exists = ExistsQuery::from_entity::<Customer>().filter(predicate);
    assert!(SqlServerCompiler::compile_exists(&exists).is_err());
    let grouped =
        AggregateQuery::from_entity::<Customer>().project([AggregateProjection::count_as("total")]);
    let sum = AggregateExpr::sum(foreign.clone());
    for query in [
        grouped.clone().group_by([foreign.clone()]),
        grouped
            .clone()
            .project([AggregateProjection::sum_as(foreign, "sum")]),
        grouped.clone().having(AggregatePredicate::gt(
            sum.clone(),
            Expr::value(SqlValue::I64(0)),
        )),
        grouped.order_by(AggregateOrderBy::desc(sum)),
    ] {
        assert!(
            SqlServerCompiler::compile_aggregate(&query)
                .unwrap_err()
                .message()
                .contains("outside the query scope")
        );
    }
}

#[test]
fn qry004_join_predicate_can_only_see_declared_sources() {
    let on = |alias| {
        Predicate::eq(
            Expr::from(Customer::id),
            Expr::column_as(Order::customer_id, alias),
        )
    };
    let base = SelectQuery::from_entity::<Customer>();
    let valid = base
        .clone()
        .inner_join_as::<Order>("a", on("a"))
        .inner_join_as::<Order>("b", on("b"));
    SqlServerCompiler::compile_select(&valid).unwrap();
    let repeated_alias =
        SelectQuery::from_entity_as::<Customer>("a").inner_join_as::<Order>("a", on("a"));
    assert!(
        SqlServerCompiler::compile_select(&repeated_alias)
            .unwrap_err()
            .message()
            .contains("duplicate source alias")
    );
    let forward = base
        .inner_join_as::<Order>("a", on("b"))
        .inner_join_as::<Order>("b", on("b"));
    let error = SqlServerCompiler::compile_select(&forward).unwrap_err();
    assert!(error.message().contains("reference b"));
}

#[test]
fn qry005_first_limits_entity_and_projected_rows_preserving_offset() {
    let query = SelectQuery::from_entity::<Customer>()
        .select([Expr::from(Customer::id)])
        .filter(Predicate::eq(
            Expr::from(Customer::active),
            Expr::value(SqlValue::Bool(true)),
        ));
    let unordered = SqlServerCompiler::compile_select_first(&query).unwrap();
    assert!(unordered.sql.starts_with("SELECT TOP (1) "));
    assert!(!unordered.sql.contains("ORDER BY"));
    let ordered = query.order_by(OrderBy::asc(Customer::id));
    let single = SqlServerCompiler::compile_select_first(&ordered).unwrap();
    assert!(single.sql.contains("ORDER BY"));
    let page = ordered.clone().paginate(Pagination::page(3, 10));
    let first = SqlServerCompiler::compile_select_first(&page).unwrap();
    let all = SqlServerCompiler::compile_select(&page).unwrap();
    assert_eq!(first.sql, all.sql);
    assert_eq!(
        first.params,
        [SqlValue::Bool(true), SqlValue::I64(20), SqlValue::I64(1)]
    );
    assert_eq!(all.params.last(), Some(&SqlValue::I64(10)));
    for limit in [0, u64::MAX] {
        assert!(
            SqlServerCompiler::compile_select_first(
                &ordered.clone().paginate(Pagination::new(0, limit))
            )
            .is_err()
        );
    }
}

#[test]
fn qry005_first_limits_groups_after_grouping() {
    let groups = AggregateQuery::from_entity::<Order>()
        .group_by([Expr::from(Order::customer_id)])
        .project([AggregateProjection::count_as("orders")])
        .order_by(AggregateOrderBy::desc(AggregateExpr::count_all()));
    let first = SqlServerCompiler::compile_aggregate_first(&groups).unwrap();
    assert!(first.sql.starts_with("SELECT TOP (1) COUNT(*)"));
    assert!(first.sql.contains("GROUP BY"));
    assert!(first.sql.contains("ORDER BY COUNT(*) DESC"));
    let paged =
        SqlServerCompiler::compile_aggregate_first(&groups.paginate(Pagination::page(2, 5)))
            .unwrap();
    assert!(!paged.sql.contains("TOP"));
    assert_eq!(paged.params, [SqlValue::I64(5), SqlValue::I64(1)]);
}

#[test]
fn qry007_known_scalar_functions_require_one_argument_even_when_nested() {
    use sql_orm_query::{SelectProjection, SqlFunction};

    for function in [
        SqlFunction::Lower,
        SqlFunction::Upper,
        SqlFunction::Len,
        SqlFunction::Trim,
        SqlFunction::Year,
        SqlFunction::Month,
        SqlFunction::Day,
    ] {
        for arity in [0, 1, 2] {
            let args = vec![Expr::value(SqlValue::Null); arity];
            let inner = Expr::function(function, args);
            let expr = Expr::unsafe_function("COALESCE", vec![inner, Expr::value(SqlValue::Null)]);
            let query = SelectQuery::from_entity::<Customer>()
                .select(vec![SelectProjection::expr_as(expr, "result")]);
            let result = SqlServerCompiler::compile_select(&query);
            if arity == 1 {
                let compiled = result.unwrap();
                assert!(
                    compiled
                        .sql
                        .contains(&format!("COALESCE({}(@P1), @P2)", function.sql_name()))
                );
                assert_eq!(compiled.params, [SqlValue::Null, SqlValue::Null]);
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.kind(), sql_orm_core::OrmErrorKind::Compile);
                assert_eq!(
                    error.message(),
                    format!(
                        "{} expects one argument, received {arity}",
                        function.sql_name()
                    )
                );
            }
        }
    }
}

#[test]
fn qry007_direct_compilation_uses_aliased_metadata_and_preserves_sql_and_params() {
    use sql_orm_sqlserver::ReadOperandTypes;
    let mut types = ReadOperandTypes::for_entity::<Customer>();
    types.bind_join::<Order>(Some("o"));
    let query = SelectQuery::from_entity_as::<Customer>("c").inner_join_as::<Order>(
        "o",
        Predicate::eq(
            Expr::column_as(Customer::id, "c"),
            Expr::column_as(Order::customer_id, "o"),
        ),
    );
    let total = Expr::column_as(Order::total_cents, "o");
    let valid = query
        .clone()
        .filter(Predicate::gt(total.clone(), SqlValue::I32(3).into()));
    assert_eq!(
        types.compile_select_first(&valid).unwrap(),
        SqlServerCompiler::compile_select_first(&valid).unwrap()
    );
    let invalid = query.filter(Predicate::eq(total, SqlValue::String("abc".into()).into()));
    assert!(
        types
            .compile_select(&invalid)
            .unwrap_err()
            .message()
            .contains("incompatible operands")
    );
}
