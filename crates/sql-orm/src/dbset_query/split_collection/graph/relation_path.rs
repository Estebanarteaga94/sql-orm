use super::*;
use crate::{ActiveTenant, DbSetGroupedQuery, Relation};
use sql_orm_core::EntityMetadata;
use sql_orm_query::{ExistsQuery, Subquery, TableRef};
use sql_orm_sqlserver::ReadOperandTypes;

/// A typed chain of navigation descriptors.
#[derive(Clone, Copy)]
pub struct Then<A, B> {
    first: A,
    next: B,
}

type Continuation<'a, J> = &'a mut dyn FnMut(&mut DbSetQueryIncludes<J>) -> Result<(), OrmError>;

/// A relationship usable in a predicate or join. Mode distinguishes a loadable path from a scalar FK.
pub trait QueryPath<E: Entity, Mode>: Copy {
    #[doc(hidden)]
    fn query_joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError>;
}

#[doc(hidden)]
pub enum NavigationPathMode {}

impl<E: Entity, P: IncludePath<E>> QueryPath<E, NavigationPathMode> for P {
    fn query_joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError> {
        self.joins(from, kind, tenant, types, steps)
    }
}

impl<E: Entity, J: Entity + TenantScopedEntity + SoftDeleteEntity>
    QueryPath<E, sql_orm_core::ForeignKeyOnly> for sql_orm_core::ForeignKeyLink<E, J>
{
    fn query_joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError> {
        let alias = self
            .alias()
            .or_else(|| types.is_some().then_some(self.name()));
        let join = DbSetQuery::<E>::relation_join(from, self.into(), kind, alias)?;
        push_visible_join::<J>(join, tenant, types, steps)
    }
}

fn push_visible_join<J: Entity + TenantScopedEntity + SoftDeleteEntity>(
    mut join: Join,
    tenant: Option<&ActiveTenant>,
    types: Option<&mut ReadOperandTypes>,
    steps: &mut Vec<(Join, &'static EntityMetadata)>,
) -> Result<TableRef, OrmError> {
    let table = join.table;
    crate::dbset_query::apply_target_policies::<J>(&mut join, tenant)?;
    if let Some(types) = types {
        types.bind_join::<J>(table.alias);
    }
    steps.push((join, J::metadata()));
    Ok(table)
}

/// Navigation paths start at E and end at Target. Each hop retains its cardinality.
pub trait IncludePath<E: Entity>: Copy {
    type Target: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity;
    type Cardinality;

    fn then<P: IncludePath<Self::Target>>(self, next: P) -> Then<Self, P> {
        Then { first: self, next }
    }

    #[doc(hidden)]
    fn register(
        self,
        graph: &mut DbSetQueryIncludes<E>,
        next: Option<Continuation<'_, Self::Target>>,
    ) -> Result<(), OrmError>;

    #[doc(hidden)]
    fn joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError>;
}

impl<E, J, C> IncludePath<E> for Relation<E, J, C>
where
    E: Entity + SoftDeleteEntity + TenantScopedEntity,
    J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity,
    C: IncludeCardinality<E, J>,
{
    type Target = J;
    type Cardinality = C;

    fn register(
        self,
        graph: &mut DbSetQueryIncludes<E>,
        next: Option<Continuation<'_, J>>,
    ) -> Result<(), OrmError> {
        graph.add_typed_path(self)?;
        graph.active_nested = next.is_some();
        if let Some(next) = next {
            let path = &mut graph.paths[graph.active_path];
            let nested = path.nested.get_or_insert_with(|| {
                let mut query = DbSetQuery::<J>::new(None, SelectQuery::from_entity::<J>());
                query.active_tenant = graph.query.active_tenant.clone();
                query.tracking_registry = graph.query.tracking_registry.clone();
                Box::new(DbSetQueryIncludes::from_query(query))
            });
            let child = nested
                .as_any_mut()
                .downcast_mut::<DbSetQueryIncludes<J>>()
                .ok_or_else(|| {
                    OrmError::compile(format!("conflicting target for path `{}`", self.name()))
                })?;
            next(child).map_err(|err| {
                OrmError::compile(format!("path `{}`: {}", self.name(), err.message()))
            })?;
        }
        Ok(())
    }

    fn joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError> {
        // Explicit joins expose navigation names in the enclosing query. EXISTS owns
        // its scope, so unaliased fields of the destination work directly there.
        let alias = self
            .alias()
            .or_else(|| types.is_some().then_some(self.name()));
        let join = DbSetQuery::<E>::navigation_join(from, self, kind, alias)?;
        if !C::supports(self.metadata().kind) {
            return Err(OrmError::compile(format!(
                "incompatible cardinality for navigation `{}`",
                self.name()
            )));
        }
        push_visible_join::<J>(join, tenant, types, steps)
    }
}

impl<E: Entity, A: IncludePath<E>, B: IncludePath<A::Target>> IncludePath<E> for Then<A, B> {
    type Target = B::Target;
    type Cardinality = B::Cardinality;

    fn register(
        self,
        graph: &mut DbSetQueryIncludes<E>,
        mut next: Option<Continuation<'_, Self::Target>>,
    ) -> Result<(), OrmError> {
        self.first.register(
            graph,
            Some(&mut |child| self.next.register(child, next.take())),
        )
    }

    fn joins(
        self,
        from: TableRef,
        kind: JoinType,
        tenant: Option<&ActiveTenant>,
        types: Option<&mut ReadOperandTypes>,
        steps: &mut Vec<(Join, &'static EntityMetadata)>,
    ) -> Result<TableRef, OrmError> {
        let mut types = types;
        let parent = self
            .first
            .joins(from, kind, tenant, types.as_deref_mut(), steps)?;
        self.next.joins(parent, kind, tenant, types, steps)
    }
}

fn relation_steps<E: Entity, Mode>(
    from: TableRef,
    joins: &[Join],
    tenant: Option<&ActiveTenant>,
    path: impl QueryPath<E, Mode>,
    kind: JoinType,
    types: Option<&mut ReadOperandTypes>,
) -> Result<Vec<(Join, &'static EntityMetadata)>, OrmError> {
    let mut steps = Vec::new();
    path.query_joins(from, kind, tenant, types, &mut steps)?;
    let mut names: std::collections::HashSet<_> = std::iter::once(from)
        .chain(joins.iter().map(|j| j.table))
        .map(|t| t.alias.unwrap_or(t.table).to_ascii_lowercase())
        .collect();
    for (join, _) in &steps {
        let alias = join.table.alias.unwrap_or(join.table.table);
        if !names.insert(alias.to_ascii_lowercase()) {
            return Err(OrmError::compile(format!(
                "conflicting relation alias `{alias}`; choose a distinct alias"
            )));
        }
    }
    Ok(steps)
}

fn path_subquery<E: Entity, Mode>(
    from: TableRef,
    joins: &[Join],
    tenant: Option<&ActiveTenant>,
    path: impl QueryPath<E, Mode>,
    filter: Predicate,
) -> Result<Subquery, OrmError> {
    let steps = relation_steps(from, joins, tenant, path, JoinType::Inner, None)?;
    let mut steps = steps.into_iter().rev();
    let last = steps.next().ok_or_else(|| {
        OrmError::compile("an existence path must have at least one relationship")
    })?;
    let correlated = |(join, entity): (Join, &'static EntityMetadata), predicate| Subquery {
        body: ExistsQuery {
            from: join.table,
            joins: Vec::new(),
            predicate: Some(Predicate::and(vec![join.on, predicate])),
        },
        entity,
    };
    Ok(steps.fold(correlated(last, filter), |child, parent| {
        correlated(parent, child.exists())
    }))
}

/// A direct descriptor or nested path usable in an existence predicate.
pub trait ExistencePath<E: Entity, J, C> {
    #[doc(hidden)]
    fn subquery(self, query: &DbSetQuery<E>, filter: Predicate) -> Result<Subquery, OrmError>;
}

impl<E, J, C, R> ExistencePath<E, J, C> for R
where
    E: Entity,
    J: Entity + SoftDeleteEntity + TenantScopedEntity,
    R: Into<sql_orm_core::QueryRelation<E, J, C>>,
{
    fn subquery(self, query: &DbSetQuery<E>, filter: Predicate) -> Result<Subquery, OrmError> {
        query.related_subquery(self, filter)
    }
}

impl<E: Entity, A: IncludePath<E>, B: IncludePath<A::Target>> ExistencePath<E, (), ()>
    for Then<A, B>
{
    fn subquery(self, query: &DbSetQuery<E>, filter: Predicate) -> Result<Subquery, OrmError> {
        path_subquery(
            query.select_query.from,
            &query.select_query.joins,
            query.active_tenant.as_ref(),
            self,
            filter,
        )
    }
}

macro_rules! relation_scope {
    ($builder:ident, $ast:ident) => {
        impl<E: Entity> $builder<E> {
            /// Matches roots by existence along a path. Unaliased paths accept the destination entity’s fields directly.
            pub fn where_has_path<Mode>(
                self,
                path: impl QueryPath<E, Mode>,
                filter: Predicate,
            ) -> Result<Self, OrmError> {
                let sub = path_subquery(
                    self.$ast.from,
                    &self.$ast.joins,
                    self.active_tenant.as_ref(),
                    path,
                    filter,
                )?;
                Ok(self.filter(sub.exists()))
            }

            fn join_relation<Mode>(
                mut self,
                path: impl QueryPath<E, Mode>,
                kind: JoinType,
            ) -> Result<Self, OrmError> {
                for (join, _) in relation_steps(
                    self.$ast.from,
                    &self.$ast.joins,
                    self.active_tenant.as_ref(),
                    path,
                    kind,
                    Some(&mut self.joined_types),
                )? {
                    self.$ast = self.$ast.join(join);
                }
                Ok(self)
            }

            // Compatibility joins preserve an unaliased destination and the caller's policy predicates.
            fn legacy_navigation_join<J: Entity, C>(
                mut self,
                relation: Relation<E, J, C>,
                kind: JoinType,
            ) -> Result<Self, OrmError> {
                let alias = relation.alias();
                let join = DbSetQuery::<E>::navigation_join(self.$ast.from, relation, kind, alias)?;
                self.joined_types.bind_join::<J>(alias);
                Ok(self.join(join))
            }

            /// Inferred navigation join with caller-managed destination visibility.
            /// Prefer `inner_join_relation` for joins scoped by destination policies.
            pub fn try_inner_join_navigation<J: Entity, C>(
                self,
                relation: Relation<E, J, C>,
            ) -> Result<Self, OrmError> {
                self.legacy_navigation_join(relation, JoinType::Inner)
            }

            /// Left navigation join with caller-managed destination visibility.
            /// Prefer `left_join_relation` for joins scoped by destination policies.
            pub fn try_left_join_navigation<J: Entity, C>(
                self,
                relation: Relation<E, J, C>,
            ) -> Result<Self, OrmError> {
                self.legacy_navigation_join(relation, JoinType::Left)
            }

            /// Joins a structured FK or a declared navigation path and applies destination policies.
            pub fn inner_join_relation<Mode>(
                self,
                path: impl QueryPath<E, Mode>,
            ) -> Result<Self, OrmError> {
                self.join_relation(path, JoinType::Inner)
            }
            pub fn left_join_relation<Mode>(
                self,
                path: impl QueryPath<E, Mode>,
            ) -> Result<Self, OrmError> {
                self.join_relation(path, JoinType::Left)
            }
        }
    };
}
relation_scope!(DbSetQuery, select_query);
relation_scope!(DbSetGroupedQuery, aggregate_query);

impl<E: Entity> DbSetGroupedQuery<E> {
    /// Restricts the input rows before grouping.
    pub fn where_has<M>(
        self,
        path: impl QueryPath<E, M>,
        filter: Predicate,
    ) -> Result<Self, OrmError> {
        self.where_has_path(path, filter)
    }

    /// Keeps input rows with no visible match along the complete path.
    pub fn where_missing<M>(
        self,
        path: impl QueryPath<E, M>,
        filter: Predicate,
    ) -> Result<Self, OrmError> {
        let sub = path_subquery(
            self.aggregate_query.from,
            &self.aggregate_query.joins,
            self.active_tenant.as_ref(),
            path,
            filter,
        )?;
        Ok(self.filter(sub.not_exists()))
    }
}

impl<E: Entity> DbSetQueryIncludes<E> {
    pub fn where_has_path<Mode>(
        mut self,
        path: impl QueryPath<E, Mode>,
        filter: Predicate,
    ) -> Result<Self, OrmError> {
        if self.error.is_some() {
            return Ok(self);
        }
        self.query = self.query.where_has_path(path, filter)?;
        Ok(self)
    }
    pub fn inner_join_relation<Mode>(
        mut self,
        path: impl QueryPath<E, Mode>,
    ) -> Result<Self, OrmError> {
        if self.error.is_some() {
            return Ok(self);
        }
        self.query = self.query.inner_join_relation(path)?;
        Ok(self)
    }
    pub fn left_join_relation<Mode>(
        mut self,
        path: impl QueryPath<E, Mode>,
    ) -> Result<Self, OrmError> {
        if self.error.is_some() {
            return Ok(self);
        }
        self.query = self.query.left_join_relation(path)?;
        Ok(self)
    }
}
