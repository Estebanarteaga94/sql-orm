//! Strict row and group composition around the regular query compiler and executor.
use super::*;
use std::marker::PhantomData;

/// Starting shape of a composed query.
pub enum Unselected {}
/// Projected output mapped by the DTO's FromRow implementation.
pub struct Dto<D>(PhantomData<fn() -> D>);

/// Retains the current SQL scope and materialization type until execution.
pub struct ComposedQuery<Q, S = Unselected> {
    query: Result<Q, OrmError>,
    shape: PhantomData<fn() -> S>,
}

impl<Q: Clone, S> Clone for ComposedQuery<Q, S> {
    fn clone(&self) -> Self {
        Self::new(self.query.clone())
    }
}

impl<Q, S> ComposedQuery<Q, S> {
    fn new(query: Result<Q, OrmError>) -> Self {
        Self {
            query,
            shape: PhantomData,
        }
    }
    fn map(self, f: impl FnOnce(Q) -> Q) -> Self {
        Self::new(self.query.map(f))
    }
}

impl<E: Entity> DbSetQuery<E> {
    /// Opt in before grouping to keep composition errors at the terminal.
    pub fn composed(self) -> ComposedQuery<Self> {
        ComposedQuery::new(Ok(self))
    }

    pub fn select_as<D: FromRow>(
        self,
        projection: impl SelectProjections,
    ) -> ComposedQuery<Self, Dto<D>> {
        self.composed().select_as(projection)
    }

    pub(super) fn group_input_conflict(&self) -> Option<&'static str> {
        if !self.select_query.projection.is_empty() {
            Some("grouping would discard the row projection")
        } else if self.select_query.pagination.is_some() {
            Some("grouping an input window requires a subquery")
        } else if !self.select_query.order_by.is_empty() {
            Some("grouping would discard the row order")
        } else if self.distinct {
            Some("grouping distinct input requires a subquery")
        } else {
            None
        }
    }
}

impl<E: Entity> DbSetGroupedQuery<E> {
    pub fn select_as<D: FromRow>(
        self,
        projection: impl AggregateProjections,
    ) -> ComposedQuery<Self, Dto<D>> {
        ComposedQuery::<_, Unselected>::new(Ok(self)).select_as(projection)
    }
}

impl<E: Entity> ComposedQuery<DbSetQuery<E>> {
    pub fn select_as<D: FromRow>(
        self,
        projection: impl SelectProjections,
    ) -> ComposedQuery<DbSetQuery<E>, Dto<D>> {
        ComposedQuery::new(self.query.and_then(|mut q| {
            if !q.select_query.projection.is_empty() {
                return Err(OrmError::compile("row projection already selected"));
            }
            let projection = projection.into_select_projections();
            if projection.is_empty() {
                return Err(OrmError::compile(
                    "DTO projection requires at least one field",
                ));
            }
            q.select_query.projection = projection;
            Ok(q)
        }))
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> ComposedQuery<DbSetQuery<E>> {
    pub fn group_by(self, keys: impl GroupByExpressions) -> ComposedQuery<DbSetGroupedQuery<E>> {
        ComposedQuery::new(self.query.and_then(|q| {
            if let Some(message) = q.group_input_conflict() {
                return Err(OrmError::compile(message));
            }
            q.group_scope(keys)
        }))
    }

    /// Loads a path and restricts its final edge while preserving parent rows.
    pub fn include_filtered<M>(
        self,
        path: impl IncludeRequest<E, M>,
        predicate: Predicate,
    ) -> DbSetQueryIncludes<E> {
        self.include(path).filter_included(predicate)
    }

    /// Enters the graph shape while preserving strict window and filter checks.
    pub fn include<M>(self, path: impl IncludeRequest<E, M>) -> DbSetQueryIncludes<E> {
        match self.query {
            Ok(query) => query.include(path),
            Err(error) => DbSetQueryIncludes::failed(error),
        }
    }

    /// Projects one scalar report over all matching rows.
    pub fn select_aggregate_as<D: FromRow>(
        self,
        fields: impl AggregateProjections,
    ) -> ComposedQuery<DbSetGroupedQuery<E>, Dto<D>> {
        ComposedQuery::<_, Unselected>::new(
            self.query.and_then(|q| q.aggregate_builder(Vec::new())),
        )
        .select_as(fields)
    }

    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        self.query.as_ref().map_err(Clone::clone)?.inspect(terminal)
    }

    /// Counts matching input rows through the entity query's normal count terminal.
    pub async fn count(self) -> Result<i64, OrmError> {
        self.query?.count().await
    }

    pub async fn count_distinct(self, expr: impl Into<Expr>) -> Result<i64, OrmError> {
        self.query?.count_distinct(expr).await
    }

    pub async fn exists(self) -> Result<bool, OrmError> {
        self.query?.exists().await
    }

    pub async fn any(self) -> Result<bool, OrmError> {
        self.exists().await
    }

    pub async fn all(self) -> Result<Vec<QueryModel<E>>, OrmError>
    where
        E: QuerySource,
    {
        self.query?.all().await
    }
    pub async fn first_tracked(self) -> Result<Option<crate::Tracked<E::Record>>, OrmError>
    where
        E: crate::TrackingSource,
    {
        self.query?.first_tracked().await
    }
    pub async fn first(self) -> Result<Option<QueryModel<E>>, OrmError>
    where
        E: QuerySource,
    {
        self.query?.first().await
    }
}

impl<E: Entity> ComposedQuery<DbSetGroupedQuery<E>> {
    pub fn select_as<D: FromRow>(
        self,
        fields: impl AggregateProjections,
    ) -> ComposedQuery<DbSetGroupedQuery<E>, Dto<D>> {
        ComposedQuery::new(self.query.and_then(|q| {
            if let Some(message) = q.discarded_input {
                return Err(OrmError::compile(message));
            }
            if !q.aggregate_query.projection.is_empty() {
                return Err(OrmError::compile("group projection already selected"));
            }
            q.try_select_aggregate(fields)
        }))
    }
}

// These operations have identical semantics on the input rows of either scope.
// Window checks refer to the active row or group SELECT, including a window
// supplied before the DTO was selected.
macro_rules! scope_methods {
    ($builder:ident, $ast:ident, $order:ty) => {
        impl<E: Entity, S> ComposedQuery<$builder<E>, S> {
            pub fn filter(self, predicate: Predicate) -> Self {
                self.map(|q| q.filter(predicate))
            }
            pub fn join(self, join: Join) -> Self {
                self.map(|q| q.join(join))
            }
            pub fn inner_join<J: Entity>(self, on: Predicate) -> Self {
                self.map(|q| q.inner_join::<J>(on))
            }
            pub fn left_join<J: Entity>(self, on: Predicate) -> Self {
                self.map(|q| q.left_join::<J>(on))
            }
            pub fn order_by(self, order: impl Into<$order>) -> Self {
                self.map(|q| q.order_by(order.into()))
            }
            pub fn left_join_relation<Mode>(self, path: impl QueryPath<E, Mode>) -> Self {
                Self::new(self.query.and_then(|q| q.left_join_relation(path)))
            }
            pub fn inner_join_relation<Mode>(self, path: impl QueryPath<E, Mode>) -> Self {
                Self::new(self.query.and_then(|q| q.inner_join_relation(path)))
            }
            pub fn where_has_path<Mode>(
                self,
                path: impl QueryPath<E, Mode>,
                filter: Predicate,
            ) -> Self {
                Self::new(self.query.and_then(|q| q.where_has_path(path, filter)))
            }
            fn window(self, apply: impl FnOnce($builder<E>) -> $builder<E>) -> Self {
                Self::new(self.query.and_then(|q| {
                    if q.$ast.pagination.is_some() {
                        return Err(OrmError::compile("query scope already has a window"));
                    }
                    Ok(apply(q))
                }))
            }
            pub fn paginate(self, page: PageRequest) -> Self {
                self.window(|q| q.paginate(page))
            }
            pub fn limit(self, n: u64) -> Self {
                self.window(|q| q.limit(n))
            }
            pub fn take(self, n: u64) -> Self {
                self.limit(n)
            }
        }
    };
}
impl<E: Entity, S> ComposedQuery<DbSetQuery<E>, S> {
    pub fn where_has<J, C>(self, path: impl ExistencePath<E, J, C>, filter: Predicate) -> Self {
        Self::new(self.query.and_then(|q| q.where_has(path, filter)))
    }
    pub fn where_missing<J, C>(self, path: impl ExistencePath<E, J, C>, filter: Predicate) -> Self {
        Self::new(self.query.and_then(|q| q.where_missing(path, filter)))
    }
}

impl<E: Entity, S> ComposedQuery<DbSetGroupedQuery<E>, S> {
    pub fn where_has<M>(self, path: impl QueryPath<E, M>, filter: Predicate) -> Self {
        Self::new(self.query.and_then(|q| q.where_has(path, filter)))
    }
    pub fn where_missing<M>(self, path: impl QueryPath<E, M>, filter: Predicate) -> Self {
        Self::new(self.query.and_then(|q| q.where_missing(path, filter)))
    }
}

scope_methods!(DbSetQuery, select_query, SortExpr);
scope_methods!(DbSetGroupedQuery, aggregate_query, AggregateOrderBy);

impl<E: Entity, S> ComposedQuery<DbSetGroupedQuery<E>, S> {
    pub fn having(self, predicate: AggregatePredicate) -> Self {
        self.map(|q| q.having(predicate))
    }
}

impl<E: Entity, S> ComposedQuery<DbSetQuery<E>, S> {
    pub fn distinct(self) -> Self {
        self.map(DbSetQuery::distinct)
    }
    pub fn with_deleted(self) -> Self {
        self.map(DbSetQuery::with_deleted)
    }
    pub fn only_deleted(self) -> Self {
        self.map(DbSetQuery::only_deleted)
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity, D: FromRow + Send>
    ComposedQuery<DbSetQuery<E>, Dto<D>>
{
    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        self.query
            .as_ref()
            .map_err(Clone::clone)?
            .inspect_as(terminal)
    }

    pub async fn all(self) -> Result<Vec<D>, OrmError> {
        self.query?.all_as().await
    }
    pub async fn first(self) -> Result<Option<D>, OrmError> {
        self.query?.first_as().await
    }
}

impl<E: Entity, D: FromRow + Send> ComposedQuery<DbSetGroupedQuery<E>, Dto<D>> {
    pub fn inspect(&self, terminal: QueryTerminal) -> Result<QueryInspection, OrmError> {
        self.query.as_ref().map_err(Clone::clone)?.inspect(terminal)
    }

    pub async fn all(self) -> Result<Vec<D>, OrmError> {
        self.query?.all_as().await
    }
    pub async fn first(self) -> Result<Option<D>, OrmError> {
        self.query?.first_as().await
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[derive(Entity, Debug, Clone)]
    struct Sale {
        #[orm(primary_key)]
        id: i64,
        region: i32,
        amount: Option<i64>,
        #[orm(has_many(Detail, foreign_key = sale_id))]
        details: Collection<Detail>,
    }

    #[derive(Entity, Debug, Clone)]
    struct Detail {
        #[orm(primary_key)]
        id: i64,
        #[orm(foreign_key(entity = Sale, column = id))]
        sale_id: i64,
    }

    #[allow(dead_code)]
    #[derive(Debug, FromRow)]
    struct Total {
        total: Option<i64>,
    }

    #[tokio::test]
    async fn conflicting_shapes_fail_without_a_connection() {
        let set = DbSet::<Sale>::disconnected();
        let f = Sale::fields();
        let total = f.amount.sum_expr();
        let errors = [
            (
                set.query()
                    .select(f.id)
                    .select_as::<Total>(f.amount)
                    .first()
                    .await
                    .unwrap_err(),
                "projection already",
            ),
            (
                set.query()
                    .select_as::<Total>((f.id.as_("total"), f.amount.as_("total")))
                    .all()
                    .await
                    .unwrap_err(),
                "duplicated",
            ),
            (
                set.query()
                    .group_by(f.region)
                    .unwrap()
                    .select_as::<Total>(f.amount)
                    .all()
                    .await
                    .unwrap_err(),
                "GROUP BY",
            ),
            (
                set.query()
                    .composed()
                    .take(1)
                    .group_by(f.region)
                    .select_as::<Total>(total.as_("total"))
                    .all()
                    .await
                    .unwrap_err(),
                "input window",
            ),
            (
                set.query()
                    .select(f.amount)
                    .group_by(f.region)
                    .unwrap()
                    .select_as::<Total>(total.as_("total"))
                    .all()
                    .await
                    .unwrap_err(),
                "row projection",
            ),
            (
                set.query()
                    .order_by(f.id.asc())
                    .composed()
                    .select_aggregate_as::<Total>(total.as_("total"))
                    .first()
                    .await
                    .unwrap_err(),
                "row order",
            ),
            (
                set.query()
                    .group_by(f.region)
                    .unwrap()
                    .select_aggregate(total.as_("a"))
                    .select_as::<Total>(total.as_("total"))
                    .first()
                    .await
                    .unwrap_err(),
                "projection already",
            ),
            (
                set.query()
                    .composed()
                    .group_by(f.region)
                    .take(1)
                    .select_as::<Total>(total.as_("total"))
                    .paginate(PageRequest::new(1, 5))
                    .first()
                    .await
                    .unwrap_err(),
                "already has a window",
            ),
        ];
        for (err, message) in errors {
            assert_eq!(err.kind(), crate::core::OrmErrorKind::Compile);
            assert!(err.message().contains(message), "{err:?}");
        }
    }

    #[test]
    fn inspection_preserves_projection_validation_and_group_window() {
        let set = DbSet::<Sale>::disconnected();
        let f = Sale::fields();
        let partial = set.query().select(f.region);
        assert!(partial.inspect(QueryTerminal::All).is_err());
        assert!(partial.inspect_as(QueryTerminal::All).is_ok());

        let flat = set.query().select_as::<Total>(f.amount.as_("total"));
        assert!(
            flat.inspect(QueryTerminal::First)
                .unwrap()
                .root
                .sql
                .contains("TOP (1)")
        );
        let report = query! {
            from sale: Sale in (set.query());
            group by sale.region;
            select Total { total: sum(sale.amount) };
            having sum(sale.amount) > 875421_i64;
        };
        let plan = report.inspect(QueryTerminal::First).unwrap();
        assert!(plan.root.sql.contains("HAVING"));
        assert_eq!(
            plan.root.parameter_types,
            [Some(crate::core::SqlServerType::BigInt)]
        );
        assert!(!plan.root.sql.contains("875421"));
        let invalid = set
            .query()
            .composed()
            .take(1)
            .group_by(f.region)
            .select_as::<Total>(f.amount.sum_expr().as_("total"));
        assert!(
            invalid
                .inspect(QueryTerminal::All)
                .unwrap_err()
                .message()
                .contains("input window")
        );
    }

    #[test]
    fn macro_flat_dto_matches_join_bindings_and_scalar_report() {
        let set = DbSet::<Sale>::disconnected();
        let f = Sale::fields();
        let d = Detail::fields().id.aliased("d");
        let flat = query! {
            from s: Sale in (set.query());
            left join s.details as d;
            where s.id > 2 && d.id != 7;
            select Total { total: d.id };
            distinct;
            order by d.id asc;
        };
        let expected = set
            .query()
            .composed()
            .left_join_relation(f.details.aliased("d"))
            .filter(f.id.gt(2).and(d.ne(7)))
            .select_as::<Total>(d.as_("total"))
            .distinct()
            .order_by(d.asc());
        let compile = |q: DbSetQuery<Sale>| {
            q.compile_rows(&q.effective_select_query().unwrap(), false)
                .unwrap()
        };
        assert_eq!(
            compile(flat.query.unwrap()),
            compile(expected.query.unwrap())
        );

        let summary = query! {
            from s: Sale in (set.query());
            select Total { total: count_rows() };
            having !(count_rows() < 1 || count_rows() > 100);
        };
        let q = summary.query.unwrap();
        assert!(q.joined_types.compile_aggregate(&q.aggregate_query).is_ok());
    }

    #[test]
    fn grouped_dto_keeps_row_filters_group_predicates_order_and_page() {
        let set = DbSet::<Sale>::disconnected();
        let f = Sale::fields();
        let sum = f.amount.sum_expr();
        let report = set
            .query()
            .composed()
            .group_by(f.region)
            .select_as::<Total>(sum.as_("total"))
            .filter(f.region.gt(0))
            .having(sum.clone().gte(SqlValue::I64(10)))
            .order_by(sum.desc())
            .paginate(PageRequest::new(2, 3));
        let mut query = report.query.unwrap();
        query.apply_root_policy();
        let compiled = query
            .joined_types
            .compile_aggregate(&query.aggregate_query)
            .unwrap();
        let equivalent = query! {
            from s: Sale in (set.query());
            where s.region > 0;
            group by s.region;
            select Total { total: sum(s.amount) };
            having sum(s.amount) >= 10_i64;
            order by sum(s.amount) desc;
            page 2 size 3;
        };
        let mut q = equivalent.query.unwrap();
        q.apply_root_policy();
        assert_eq!(
            compiled,
            q.joined_types
                .compile_aggregate(&q.aggregate_query)
                .unwrap()
        );
        insta::assert_snapshot!(
            "composed_grouped_dto",
            format!("{}\n{:?}", compiled.sql, compiled.params)
        );
    }
}
