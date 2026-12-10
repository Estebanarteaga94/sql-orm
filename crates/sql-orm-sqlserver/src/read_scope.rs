use sql_orm_core::OrmError;
use sql_orm_query::{AggregateExpr, AggregatePredicate, Expr, Join, Predicate, TableRef};

/// Sources visible in one SELECT block. Each JOIN's ON sees the prefix ending at that join.
#[derive(Clone)]
pub(crate) struct ReadScope(Vec<TableRef>);

impl ReadScope {
    pub(crate) fn new(root: TableRef, joins: &[Join]) -> Result<Self, OrmError> {
        Self(Vec::new()).nested(root, joins)
    }

    fn nested(&self, root: TableRef, joins: &[Join]) -> Result<Self, OrmError> {
        let mut scope = self.clone();
        let start = scope.0.len();
        scope.0.push(root);
        for join in joins {
            if scope.0[start..].contains(&join.table) {
                return Err(OrmError::compile(
                    "SQL Server join compilation requires aliases for repeated table sources",
                ));
            }
            if let Some(alias) = join.table.alias {
                if scope.0[start..]
                    .iter()
                    .any(|source| source.alias.is_some_and(|a| a.eq_ignore_ascii_case(alias)))
                {
                    return Err(OrmError::compile(format!(
                        "duplicate source alias `{alias}`"
                    )));
                }
            }
            scope.0.push(join.table);
            scope.predicate(&join.on)?;
        }
        Ok(scope)
    }

    pub(crate) fn table(&self, table: TableRef) -> Result<(), OrmError> {
        let visible = self
            .0
            .iter()
            .rev()
            .find(|source| match (table.alias, source.alias) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                (None, None) => table.schema == source.schema && table.table == source.table,
                _ => false,
            });
        if visible == Some(&table) {
            return Ok(());
        }
        Err(OrmError::compile(format!(
            "source {}.{} (reference {}) is outside the query scope",
            table.schema,
            table.table,
            table.reference_name()
        )))
    }

    pub(crate) fn expr(&self, expr: &Expr) -> Result<(), OrmError> {
        match expr {
            Expr::Column(col) => self.table(col.table),
            Expr::Value(_) => Ok(()),
            Expr::Unary { expr, .. } => self.expr(expr),
            Expr::Binary { left, right, .. } => {
                self.expr(left)?;
                self.expr(right)
            }
            Expr::Function { args, .. } | Expr::UnsafeFunction { args, .. } => {
                args.iter().try_for_each(|e| self.expr(e))
            }
        }
    }

    pub(crate) fn predicate(&self, p: &Predicate) -> Result<(), OrmError> {
        use Predicate::*;
        match p {
            Eq(a, b)
            | Ne(a, b)
            | Gt(a, b)
            | Gte(a, b)
            | Lt(a, b)
            | Lte(a, b)
            | Like(a, b)
            | LikeEscaped(a, b, _) => {
                self.expr(a)?;
                self.expr(b)
            }
            Exists(sub) | NotExists(sub) => self.subquery(sub, None),
            InSubquery(outer, selected, sub) => {
                self.expr(outer)?;
                self.subquery(sub, Some(selected))
            }
            In(e, _) | NotIn(e, _) | IsNull(e) | IsNotNull(e) => self.expr(e),
            Not(p) => self.predicate(p),
            And(ps) | Or(ps) => ps.iter().try_for_each(|p| self.predicate(p)),
        }
    }

    fn subquery(
        &self,
        sub: &sql_orm_query::Subquery,
        selected: Option<&Expr>,
    ) -> Result<(), OrmError> {
        let body = &sub.body;
        if body.from.schema != sub.entity.schema || body.from.table != sub.entity.table {
            return Err(OrmError::compile(
                "subquery root does not match entity metadata",
            ));
        }
        let scope = self.nested(body.from, &body.joins)?;
        if let Some(expr) = selected {
            scope.expr(expr)?;
        }
        if let Some(p) = &body.predicate {
            scope.predicate(p)?;
        }
        Ok(())
    }

    pub(crate) fn aggregate(&self, e: &AggregateExpr) -> Result<(), OrmError> {
        use AggregateExpr::*;
        match e {
            CountAll => Ok(()),
            GroupKey(e) | Count(e) | CountDistinct(e) | Sum(e) | Avg(e) | Min(e) | Max(e) => {
                self.expr(e)
            }
        }
    }

    pub(crate) fn having(&self, p: &AggregatePredicate) -> Result<(), OrmError> {
        use AggregatePredicate::*;
        match p {
            Eq(a, b) | Ne(a, b) | Gt(a, b) | Gte(a, b) | Lt(a, b) | Lte(a, b) => {
                self.aggregate(a)?;
                self.expr(b)
            }
            Not(p) => self.having(p),
            And(ps) | Or(ps) => ps.iter().try_for_each(|p| self.having(p)),
        }
    }
}
