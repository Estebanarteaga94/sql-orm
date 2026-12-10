//! Operand checks for predicates whose table sources have entity metadata.
use sql_orm_core::{EntityMetadata, OrmError, SqlServerType, SqlValue};
use sql_orm_query::{Expr, Predicate, SelectQuery, SqlFunction, TableRef};

#[derive(Clone, Default)]
pub(crate) struct JoinedTypes(Vec<(TableRef, &'static EntityMetadata)>);

impl JoinedTypes {
    pub(crate) fn bind(&mut self, source: TableRef, entity: &'static EntityMetadata) {
        self.0.push((source, entity));
    }

    pub(crate) fn validate(
        &self,
        query: &SelectQuery,
        root: &'static EntityMetadata,
    ) -> Result<(), OrmError> {
        let sources = |table: TableRef| {
            if table == query.from && table.schema == root.schema && table.table == root.table {
                Some(root)
            } else {
                self.0
                    .iter()
                    .find(|(source, _)| *source == table)
                    .map(|(_, entity)| *entity)
            }
        };
        for join in &query.joins {
            validate_predicate(&join.on, &sources)?;
        }
        if let Some(predicate) = &query.predicate {
            validate_predicate(predicate, &sources)?;
        }
        Ok(())
    }
}

type Sources<'a> = dyn Fn(TableRef) -> Option<&'static EntityMetadata> + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Text,
    Numeric,
    Date,
    Time,
    DateTime,
    Bool,
    Uuid,
    Binary,
}

fn family(ty: SqlServerType) -> Option<Family> {
    use SqlServerType::*;
    Some(match ty {
        TinyInt | SmallInt | Int | BigInt | Decimal | Money | Float => Family::Numeric,
        NVarChar => Family::Text,
        Date => Family::Date,
        Time => Family::Time,
        DateTime2 | DateTimeOffset => Family::DateTime,
        Bit => Family::Bool,
        UniqueIdentifier => Family::Uuid,
        RowVersion | VarBinary => Family::Binary,
        Custom(_) => return None,
    })
}

fn value_family(value: &SqlValue) -> Option<Family> {
    Some(match value {
        SqlValue::Null => return None,
        SqlValue::TypedNull(ty) => return family(*ty),
        SqlValue::I32(_) | SqlValue::I64(_) | SqlValue::Decimal(_) | SqlValue::F64(_) => {
            Family::Numeric
        }
        SqlValue::Bool(_) => Family::Bool,
        SqlValue::Uuid(_) => Family::Uuid,
        SqlValue::Bytes(_) => Family::Binary,
        SqlValue::String(_) => Family::Text,
        SqlValue::Date(_) => Family::Date,
        SqlValue::Time(_) => Family::Time,
        SqlValue::DateTime(_) | SqlValue::DateTimeOffset(_) => Family::DateTime,
    })
}

fn require(ty: Option<Family>, allowed: &[Family], operation: &str) -> Result<(), OrmError> {
    if let Some(ty) = ty.filter(|ty| !allowed.contains(ty)) {
        return Err(OrmError::compile(format!(
            "{operation} expects {allowed:?}, received {ty:?}"
        )));
    }
    Ok(())
}

fn operand(expr: &Expr, sources: &Sources<'_>) -> Result<Option<Family>, OrmError> {
    use Family::*;
    Ok(match expr {
        Expr::Column(col) => sources(col.table)
            .and_then(|e| e.column(col.column_name))
            .and_then(|c| family(c.sql_type)),
        Expr::Value(value) => value_family(value),
        Expr::Function { function, args } => {
            let [arg] = args.as_slice() else {
                return Err(OrmError::compile(format!(
                    "{} expects one argument, received {}",
                    function.sql_name(),
                    args.len()
                )));
            };
            let (inputs, result): (&[Family], Family) = match function {
                SqlFunction::Upper | SqlFunction::Lower | SqlFunction::Trim => (&[Text], Text),
                SqlFunction::Len => (&[Text], Numeric),
                SqlFunction::Year | SqlFunction::Month | SqlFunction::Day => {
                    (&[Date, DateTime], Numeric)
                }
            };
            require(operand(arg, sources)?, inputs, function.sql_name())?;
            Some(result)
        }
        Expr::UnsafeFunction { args, .. } => {
            for arg in args {
                operand(arg, sources)?;
            }
            None
        }
        Expr::Unary { expr, .. } => {
            require(operand(expr, sources)?, &[Numeric], "negation")?;
            Some(Numeric)
        }
        Expr::Binary { left, op, right } => {
            let left = operand(left, sources)?;
            let right = operand(right, sources)?;
            if *op == sql_orm_query::BinaryOp::Add {
                let allowed = [Numeric, Text, Binary];
                require(left, &allowed, "+")?;
                require(right, &allowed, "+")?;
                compatible(left, right, "+")?;
                left.or(right)
            } else {
                require(left, &[Numeric], "arithmetic")?;
                require(right, &[Numeric], "arithmetic")?;
                Some(Numeric)
            }
        }
    })
}

fn compatible(
    left: Option<Family>,
    right: Option<Family>,
    operation: &str,
) -> Result<(), OrmError> {
    use Family::*;
    let (Some(left), Some(right)) = (left, right) else {
        return Ok(());
    };
    if left != right && !matches!((left, right), (Date, DateTime) | (DateTime, Date)) {
        return Err(OrmError::compile(format!(
            "{operation} has incompatible operands {left:?} and {right:?}"
        )));
    }
    Ok(())
}

fn validate_predicate(p: &Predicate, sources: &Sources<'_>) -> Result<(), OrmError> {
    use Predicate::*;
    match p {
        Eq(a, b) | Ne(a, b) | Lt(a, b) | Lte(a, b) | Gt(a, b) | Gte(a, b) => {
            let left = operand(a, sources)?;
            let right = operand(b, sources)?;
            if matches!(p, Eq(..) | Ne(..))
                && [a, b]
                    .iter()
                    .any(|e| matches!(e, Expr::Value(v) if v.is_null()))
            {
                return Ok(());
            }
            compatible(left, right, "comparison")
        }
        Like(a, b) | LikeEscaped(a, b, _) => {
            require(operand(a, sources)?, &[Family::Text], "LIKE")?;
            require(operand(b, sources)?, &[Family::Text], "LIKE")
        }
        IsNull(e) | IsNotNull(e) => operand(e, sources).map(|_| ()),
        And(ps) | Or(ps) => ps.iter().try_for_each(|p| validate_predicate(p, sources)),
        Not(p) => validate_predicate(p, sources),
    }
}

#[cfg(test)]
mod tests {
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
}
