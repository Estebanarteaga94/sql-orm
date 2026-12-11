use crate::prelude::*;
use crate::query::{Expr, Predicate, SelectQuery};
use chrono::NaiveDate;
use sql_orm_core::OrmErrorKind;

#[derive(Entity)]
struct Payment {
    #[orm(primary_key)]
    id: i64,
    amount: i64,
    paid_on: NaiveDate,
}

#[derive(Entity)]
struct Invoice {
    #[orm(primary_key)]
    id: i64,
    description: String,
}

#[tokio::test]
async fn qry007_checks_nested_functions_and_arithmetic_in_filters() {
    use crate::query::{BinaryOp, SqlFunction};
    use sql_orm_core::SqlValue;
    let set = DbSet::<Payment>::disconnected();
    let one = Expr::value(SqlValue::I32(1));
    for (expr, operation) in [
        (
            Expr::function(SqlFunction::Lower, vec![Expr::from(Payment::amount)]),
            "LOWER",
        ),
        (
            Expr::binary(
                Expr::from(Payment::paid_on),
                BinaryOp::Multiply,
                one.clone(),
            ),
            "arithmetic",
        ),
        (
            Expr::function(SqlFunction::Year, vec![Expr::from(Payment::paid_on)]),
            "comparison",
        ),
    ] {
        let predicate = Predicate::eq(expr, Expr::value(SqlValue::String(String::from("x"))));
        let error = set
            .query()
            .filter(Predicate::negate(predicate))
            .count()
            .await
            .unwrap_err();
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert!(error.message().contains(operation));
    }
    let year = Expr::function(SqlFunction::Year, vec![Expr::from(Payment::paid_on)]);
    let error = set
        .query()
        .filter(Predicate::gt(year, one))
        .exists()
        .await
        .unwrap_err();
    assert_eq!(error.kind(), OrmErrorKind::Execution);
}

#[tokio::test]
async fn qry007_checks_root_and_joined_columns_before_io() {
    let set = DbSet::<Payment>::disconnected();
    for (predicate, message) in [
        (Payment::id.eq("abc".to_owned()), "comparison"),
        (Payment::amount.contains("12"), "LIKE"),
    ] {
        let error = set.query().filter(predicate).exists().await.unwrap_err();
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert!(error.message().contains(message));
    }
    let wrong_join = Predicate::eq(Expr::from(Payment::id), Expr::from(Invoice::description));
    let error = set
        .query()
        .inner_join::<Invoice>(wrong_join)
        .count()
        .await
        .unwrap_err();
    assert_eq!(error.kind(), OrmErrorKind::Compile);

    let root = SelectQuery::from_entity_as::<Payment>("p");
    let error = set
        .query_with(root.clone())
        .filter(Payment::amount.aliased("p").starts_with("1"))
        .exists()
        .await
        .unwrap_err();
    assert_eq!(error.kind(), OrmErrorKind::Compile);

    let date = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    let same_key = Predicate::eq(
        Expr::from(Payment::id.aliased("p")),
        Expr::from(Invoice::id),
    );
    let error = set
        .query_with(root)
        .left_join::<Invoice>(same_key)
        .filter(Payment::amount.aliased("p").gt(3_i32))
        .filter(Payment::paid_on.aliased("p").eq(date))
        .filter(Payment::paid_on.aliased("p").is_null())
        .filter(Invoice::description.contains("paid"))
        .exists()
        .await
        .unwrap_err();
    // A valid query reaches the disconnected executor.
    assert_eq!(error.kind(), OrmErrorKind::Execution);
}

#[tokio::test]
async fn qry007_validates_only_the_projection_used_by_the_terminal() {
    use crate::query::{SelectProjection, SqlFunction};
    let set = DbSet::<Payment>::disconnected();
    let projected = || {
        set.query().select(SelectProjection::expr_as(
            Expr::function(SqlFunction::Lower, vec![Payment::amount.into()]),
            "value",
        ))
    };
    assert!(
        projected()
            .first_as::<Payment>()
            .await
            .err()
            .unwrap()
            .message()
            .contains("LOWER")
    );
    assert_eq!(
        projected().count().await.unwrap_err().kind(),
        OrmErrorKind::Execution
    );
    assert_eq!(
        projected().exists().await.unwrap_err().kind(),
        OrmErrorKind::Execution
    );
    assert!(
        set.query()
            .sum::<i64>(Payment::paid_on)
            .await
            .unwrap_err()
            .message()
            .contains("SUM")
    );
}

#[tokio::test]
async fn qry007_validates_group_keys_aggregates_having_and_ordering() {
    use crate::query::{
        AggregateExpr, AggregateOrderBy, AggregatePredicate, AggregateProjection, SqlFunction,
    };
    use sql_orm_core::SqlValue;
    let set = DbSet::<Payment>::disconnected();
    let grouped = || {
        set.query()
            .inner_join::<Invoice>(Predicate::eq(Payment::id.into(), Invoice::id.into()))
            .group_by(Payment::paid_on)
            .unwrap()
            .select_aggregate(AggregateProjection::sum_as(Payment::amount, "total"))
    };
    let invalid = [
        (
            grouped().having(AggregatePredicate::negate(AggregatePredicate::gt(
                AggregateExpr::sum(Payment::amount),
                SqlValue::String("abc".into()),
            ))),
            "HAVING",
        ),
        (
            grouped().order_by(AggregateOrderBy::desc(AggregateExpr::avg(
                Invoice::description,
            ))),
            "AVG",
        ),
        (
            grouped().select_aggregate(AggregateProjection::sum_as(Invoice::description, "total")),
            "SUM",
        ),
        (
            set.query()
                .group_by(Expr::function(SqlFunction::Upper, vec![Payment::id.into()]))
                .unwrap()
                .select_aggregate(AggregateProjection::count_as("total")),
            "UPPER",
        ),
    ];
    for (query, operation) in invalid {
        let error = query.first_as::<Payment>().await.err().unwrap();
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert!(error.message().contains(operation), "{error}");
    }
    let error = grouped()
        .having(AggregatePredicate::gt(
            AggregateExpr::sum(Payment::amount),
            SqlValue::I32(0),
        ))
        .all_as::<Payment>()
        .await
        .err()
        .unwrap();
    assert_eq!(error.kind(), OrmErrorKind::Execution);
}

#[tokio::test]
async fn qry009_row_terminals_check_distinct_order_but_scalar_terminals_discard_it() {
    let set = DbSet::<Payment>::disconnected();
    let query = || {
        set.query()
            .distinct()
            .select(Payment::id)
            .order_by(Payment::amount.asc())
            .take(1)
    };
    let error = query().first_as::<Payment>().await.err().unwrap();
    assert_eq!(error.kind(), OrmErrorKind::Compile);
    assert!(
        error
            .message()
            .contains("SELECT DISTINCT requires ORDER BY")
    );
    // Reaching the disconnected executor shows that preparation discarded the row window.
    assert_eq!(
        query().count().await.unwrap_err().kind(),
        OrmErrorKind::Execution
    );
    assert_eq!(
        query()
            .count_distinct(Payment::id)
            .await
            .unwrap_err()
            .kind(),
        OrmErrorKind::Execution
    );
    assert_eq!(
        query().exists().await.unwrap_err().kind(),
        OrmErrorKind::Execution
    );
}
