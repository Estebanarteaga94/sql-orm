//! SQL Server read compilation with explicit entity metadata.
use crate::SqlServerCompiler;
use sql_orm_core::{Entity, EntityMetadata, OrmError, SqlServerType, SqlValue};
use sql_orm_query::{
    AggregateExpr, AggregatePredicate, AggregateQuery, CompiledQuery, Expr, Join, Predicate,
    SelectQuery, SqlFunction, TableRef,
};

/// Resolves column types against the root entity and any registered join sources.
/// Bind each joined alias separately. Unknown source and custom types defer to SQL Server.
#[derive(Clone)]
pub struct ReadOperandTypes {
    root: &'static EntityMetadata,
    joins: Vec<(TableRef, &'static EntityMetadata)>,
}

impl ReadOperandTypes {
    pub fn for_entity<E: Entity>() -> Self {
        Self {
            root: E::metadata(),
            joins: Vec::new(),
        }
    }

    /// Registers a joined entity under the table reference used in the AST.
    pub fn bind_join<E: Entity>(&mut self, alias: Option<&'static str>) {
        let mut source = TableRef::for_entity::<E>();
        source.alias = alias;
        self.joins.push((source, E::metadata()));
    }

    fn sources(&self, from: TableRef) -> impl Fn(TableRef) -> Option<&'static EntityMetadata> + '_ {
        move |table| {
            let entity = if table == from {
                self.root
            } else {
                self.joins.iter().find(|(source, _)| *source == table)?.1
            };
            (table.schema == entity.schema && table.table == entity.table).then_some(entity)
        }
    }

    /// Checks filters shared by row, existence, and aggregate terminals.
    pub fn validate_filters(
        &self,
        from: TableRef,
        joins: &[Join],
        predicate: Option<&Predicate>,
    ) -> Result<(), OrmError> {
        if from.schema != self.root.schema || from.table != self.root.table {
            return Err(OrmError::compile(format!(
                "expected root {}.{}, received {}.{}",
                self.root.schema, self.root.table, from.schema, from.table
            )));
        }
        let sources = self.sources(from);
        for join in joins {
            validate_predicate(&join.on, &sources)?;
        }
        if let Some(predicate) = predicate {
            validate_predicate(predicate, &sources)?;
        }
        Ok(())
    }

    /// Compiles all selected rows after checking operand types.
    pub fn compile_select(&self, query: &SelectQuery) -> Result<CompiledQuery, OrmError> {
        self.validate_select(query)?;
        SqlServerCompiler::compile_select(query)
    }

    /// Compiles the first selected row with the same type checks.
    pub fn compile_select_first(&self, query: &SelectQuery) -> Result<CompiledQuery, OrmError> {
        self.validate_select(query)?;
        SqlServerCompiler::compile_select_first(query)
    }

    pub fn compile_distinct_select(&self, query: &SelectQuery) -> Result<CompiledQuery, OrmError> {
        self.validate_select(query)?;
        SqlServerCompiler::compile_distinct_select(query)
    }

    pub fn compile_distinct_select_first(
        &self,
        query: &SelectQuery,
    ) -> Result<CompiledQuery, OrmError> {
        self.validate_select(query)?;
        SqlServerCompiler::compile_distinct_select_first(query)
    }

    /// Compiles all aggregate rows after checking operand types.
    pub fn compile_aggregate(&self, query: &AggregateQuery) -> Result<CompiledQuery, OrmError> {
        self.validate_aggregate(query)?;
        SqlServerCompiler::compile_aggregate(query)
    }

    /// Compiles the first aggregate row with the same type checks.
    pub fn compile_aggregate_first(
        &self,
        query: &AggregateQuery,
    ) -> Result<CompiledQuery, OrmError> {
        self.validate_aggregate(query)?;
        SqlServerCompiler::compile_aggregate_first(query)
    }

    /// Checks filters and every expression in the selected projection.
    fn validate_select(&self, query: &SelectQuery) -> Result<(), OrmError> {
        self.validate_filters(query.from, &query.joins, query.predicate.as_ref())?;
        let sources = self.sources(query.from);
        for p in &query.projection {
            operand(&p.expr, &sources)?;
        }
        for order in &query.order_by {
            operand(&order.expr, &sources)?;
        }
        Ok(())
    }

    /// Checks filters, keys, projections, HAVING and aggregate ordering.
    fn validate_aggregate(&self, query: &AggregateQuery) -> Result<(), OrmError> {
        self.validate_filters(query.from, &query.joins, query.predicate.as_ref())?;
        let sources = self.sources(query.from);
        for key in &query.group_by {
            operand(key, &sources)?;
        }
        for p in &query.projection {
            aggregate(&p.expr, &sources)?;
        }
        if let Some(predicate) = &query.having {
            having(predicate, &sources)?;
        }
        for order in &query.order_by {
            aggregate(&order.expr, &sources)?;
        }
        Ok(())
    }
}

fn aggregate(expr: &AggregateExpr, sources: &Sources<'_>) -> Result<Option<Family>, OrmError> {
    use AggregateExpr::*;
    match expr {
        Binary { left, right, .. } => {
            require(
                aggregate(left, sources)?,
                &[Family::Numeric],
                "aggregate arithmetic",
            )?;
            require(
                aggregate(right, sources)?,
                &[Family::Numeric],
                "aggregate arithmetic",
            )?;
            Ok(Some(Family::Numeric))
        }
        CountAll => Ok(Some(Family::Numeric)),
        Count(e) | CountDistinct(e) => {
            operand(e, sources)?;
            Ok(Some(Family::Numeric))
        }
        Sum(e) | Avg(e) => {
            let name = if matches!(expr, Sum(_)) { "SUM" } else { "AVG" };
            require(operand(e, sources)?, &[Family::Numeric], name)?;
            Ok(Some(Family::Numeric))
        }
        GroupKey(e) => operand(e, sources),
        Min(e) | Max(e) => {
            let ty = operand(e, sources)?;
            if ty == Some(Family::Bool) {
                return Err(OrmError::compile("MIN and MAX do not accept bit operands"));
            }
            Ok(ty)
        }
    }
}

fn having(p: &AggregatePredicate, sources: &Sources<'_>) -> Result<(), OrmError> {
    use AggregatePredicate::*;
    match p {
        Compare(a, _, b) => compatible(aggregate(a, sources)?, aggregate(b, sources)?, "HAVING"),
        Eq(a, b) | Ne(a, b) | Lt(a, b) | Lte(a, b) | Gt(a, b) | Gte(a, b) => {
            compatible(aggregate(a, sources)?, operand(b, sources)?, "HAVING")
        }
        And(ps) | Or(ps) => ps.iter().try_for_each(|p| having(p, sources)),
        Not(p) => having(p, sources),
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

fn subquery_operand(
    sub: &sql_orm_query::Subquery,
    selected: Option<&Expr>,
    parent: &Sources<'_>,
) -> Result<Option<Family>, OrmError> {
    let body = &sub.body;
    let sources = |table| {
        if table == body.from {
            Some(sub.entity)
        } else if body.joins.iter().any(|join| join.table == table) {
            None
        } else {
            parent(table)
        }
    };
    for join in &body.joins {
        validate_predicate(&join.on, &sources)?;
    }
    if let Some(p) = &body.predicate {
        validate_predicate(p, &sources)?;
    }
    match selected {
        Some(e) => operand(e, &sources),
        None => Ok(None),
    }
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
        Exists(sub) | NotExists(sub) => subquery_operand(sub, None, sources).map(|_| ()),
        InSubquery(outer, selected, sub) => compatible(
            operand(outer, sources)?,
            subquery_operand(sub, Some(selected), sources)?,
            "IN subquery",
        ),
        In(expr, values) | NotIn(expr, values) => {
            let ty = operand(expr, sources)?;
            for value in values {
                if !value.is_null() {
                    compatible(ty, value_family(value), "IN list")?;
                }
            }
            Ok(())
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
