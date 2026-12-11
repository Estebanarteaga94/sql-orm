mod relation_path;
mod strategy;
use super::*;
use crate::context::SharedConnectionGuard;
use crate::{DbSetQuery, IncludeNavigation, PageRequest, TrackingRegistryHandle};
pub use relation_path::{ExistencePath, IncludePath, QueryPath, Then};
use sql_orm_query::{Join, SortExpr};
use sql_orm_tiberius::MssqlRow;
use std::{any::Any, future::Future, pin::Pin};
pub use strategy::{IncludeRequest, JoinedRelation, RelationLoadExt};

/// Loads an entity graph using joined relationships and batched paths.
/// Returns the graph after every batch and relationship assignment succeeds.
pub struct DbSetQueryIncludes<E: Entity> {
    pub(super) query: DbSetQuery<E>,
    paths: Vec<Path<E>>,
    active_path: usize,
    active_nested: bool,
    error: Option<OrmError>,
}

pub(super) struct GraphPlan {
    pub(super) roots: CompiledQuery,
    pub(super) children: Vec<ChildPlan>,
    root_pk: &'static str,
    materialize_joins: bool,
    row_limit: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgeLoad {
    Batch,
    Join { limit: Option<usize> },
}

impl EdgeLoad {
    fn joined(self) -> bool {
        matches!(self, Self::Join { .. })
    }
    fn limit(self) -> Option<usize> {
        match self {
            Self::Batch => None,
            Self::Join { limit } => limit,
        }
    }
}

struct Path<E: Entity> {
    load: EdgeLoad,
    target: &'static EntityMetadata,
    many: bool,
    apply_policies: fn(&mut Join, Option<&crate::ActiveTenant>) -> Result<(), OrmError>,
    target_type: std::any::TypeId,
    endpoint: &'static NavigationMetadata,
    tracked_edge: Option<crate::MappedEdge>,
    alias: &'static str,
    join: Join,
    prepare: fn(&DbSetQuery<E>, &Path<E>) -> Result<ChildPlan, OrmError>,
    nested: Option<Box<dyn NestedGraph>>,
    new_values: fn() -> Box<dyn RelatedValues<E>>,
}

impl<E: Entity> Clone for DbSetQueryIncludes<E> {
    fn clone(&self) -> Self {
        Self {
            query: self.query.clone(),
            paths: self.paths.clone(),
            active_path: self.active_path,
            active_nested: self.active_nested,
            error: self.error.clone(),
        }
    }
}

impl<E: Entity> Clone for Path<E> {
    fn clone(&self) -> Self {
        Self {
            load: self.load,
            target: self.target,
            many: self.many,
            apply_policies: self.apply_policies,
            target_type: self.target_type,
            endpoint: self.endpoint,
            tracked_edge: self.tracked_edge,
            alias: self.alias,
            join: self.join.clone(),
            prepare: self.prepare,
            new_values: self.new_values,
            nested: self.nested.as_ref().map(|graph| graph.clone_box()),
        }
    }
}

trait NestedGraph: Send + Sync {
    fn clone_box(&self) -> Box<dyn NestedGraph>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn filter_selected(&mut self, predicate: Predicate);
    fn validate(&self) -> Result<(), OrmError>;
    fn plans(&self) -> Result<Vec<ChildPlan>, OrmError>;
    fn loaded_paths(&self) -> crate::LoadedPaths;
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> NestedGraph for DbSetQueryIncludes<E> {
    fn loaded_paths(&self) -> crate::LoadedPaths {
        crate::LoadedPaths {
            children: self
                .paths
                .iter()
                .map(|p| {
                    (p.endpoint.rust_field, {
                        let mut paths = p
                            .nested
                            .as_ref()
                            .map(|n| n.loaded_paths())
                            .unwrap_or_default();
                        paths.mapped_edge = p.tracked_edge;
                        paths
                    })
                })
                .collect(),
            mapped_edge: None,
        }
    }
    fn plans(&self) -> Result<Vec<ChildPlan>, OrmError> {
        self.child_plans()
    }
    fn validate(&self) -> Result<(), OrmError> {
        self.validate_paths()
    }
    fn clone_box(&self) -> Box<dyn NestedGraph> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn filter_selected(&mut self, predicate: Predicate) {
        self.filter_selected_path(predicate);
    }
}

type LevelFuture<'a> = Pin<Box<dyn Future<Output = Result<bool, OrmError>> + Send + 'a>>;
struct LoadedPath<E> {
    name: &'static str,
    values: Box<dyn RelatedValues<E>>,
    plan: ChildPlan,
}

trait RelatedValues<E>: Send + Sync {
    fn collect(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        pk: &str,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError>;
    fn collect_single(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        alias: &'static str,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError>;
    fn collect_joined(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        alias: &'static str,
        limit: Option<usize>,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError>;
    fn next_level<'a>(
        &'a mut self,
        nested: &'a dyn NestedGraph,
        plans: &'a mut Vec<ChildPlan>,
        conn: &'a mut SharedConnectionGuard<'_>,
    ) -> LevelFuture<'a>;
    fn attach(self: Box<Self>, navigation: &str, roots: &mut [E]) -> Result<(), OrmError>;
}

// Keep each visible child once while loading its descendants. Links retain its
// position under every parent, including shared targets of a belongs_to.
struct LoadedChildren<J> {
    roots: SplitRoots<J>,
    links: Vec<(usize, usize)>,
    paths: Vec<LoadedPath<J>>,
}

type Attach<E, J> = fn(&mut E, &str, Vec<J>) -> Result<(), OrmError>;
struct Values<E, J> {
    single_rows: Vec<(usize, J)>,
    seen: std::collections::HashSet<(usize, Option<Key>)>,
    rows: Vec<(usize, Key, J)>,
    children: Option<LoadedChildren<J>>,
    assign: Attach<E, J>,
}

impl<E: Entity, J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity> RelatedValues<E>
    for Values<E, J>
{
    fn collect(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        pk: &str,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError> {
        let child = PrefixedRow {
            row,
            prefix: "child__".to_owned(),
        };
        let key = Key::new(child.get_required(pk)?)?;
        let value = identity_mapped_navigation_value(
            tracking,
            Some(key.0.clone()),
            J::read_graph_row(&child)?,
        );
        self.rows.push((index, key, value));
        Ok(())
    }
    fn collect_single(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        alias: &'static str,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError> {
        if let Some(entity) = crate::dbset_query::materialize_prefixed_entity::<J>(row, alias)? {
            let key = crate::dbset_query::prefixed_primary_key_value::<J>(row, alias)?;
            self.single_rows.push((
                index,
                identity_mapped_navigation_value(tracking, key, entity),
            ));
        }
        Ok(())
    }
    fn collect_joined(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        alias: &'static str,
        limit: Option<usize>,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError> {
        let child = PrefixedRow {
            row,
            prefix: crate::dbset_query::include_prefix(alias),
        };
        let pk = J::metadata().primary_key.columns[0]; // validated by prepare_relation
        let key = child.try_get(pk)?.filter(|v| !v.is_null());
        let identity = key.clone().map(Key::new).transpose()?;
        if self.seen.insert((index, identity)) {
            if let Some(max) = limit
                && self.seen.len() > max
            {
                return Err(OrmError::compile(format!(
                    "joined relation `{alias}` exceeded the configured limit of {max} rows"
                )));
            }
            if let Some(key) = key {
                let entity = identity_mapped_navigation_value(
                    tracking,
                    Some(key.clone()),
                    J::read_graph_row(&child)?,
                );
                self.rows.push((index, Key::new(key)?, entity));
            }
        }
        Ok(())
    }
    fn next_level<'a>(
        &'a mut self,
        nested: &'a dyn NestedGraph,
        plans: &'a mut Vec<ChildPlan>,
        conn: &'a mut SharedConnectionGuard<'_>,
    ) -> LevelFuture<'a> {
        Box::pin(async move {
            let graph = nested
                .as_any()
                .downcast_ref::<DbSetQueryIncludes<J>>()
                .ok_or_else(|| OrmError::compile("incompatible nested include target"))?;
            if let Some(children) = &mut self.children {
                return graph.next_level(conn, &mut children.paths).await;
            }
            if self.rows.is_empty() {
                return Ok(false);
            }
            let mut roots = SplitRoots::new(Vec::new());
            let mut links = Vec::with_capacity(self.rows.len());
            for (parent, key, value) in self.rows.drain(..) {
                links.push((parent, roots.insert(key, value)));
            }
            let paths = graph
                .fetch_paths(conn, &roots, std::mem::take(plans))
                .await?;
            self.children = Some(LoadedChildren {
                roots,
                links,
                paths,
            });
            Ok(true)
        })
    }

    fn attach(self: Box<Self>, navigation: &str, roots: &mut [E]) -> Result<(), OrmError> {
        let mut groups: Vec<Vec<J>> = (0..roots.len()).map(|_| Vec::new()).collect();
        if let Some(mut children) = self.children {
            for path in children.paths {
                path.values
                    .attach(path.name, &mut children.roots.entities)?;
            }
            for (parent, child) in children.links {
                groups[parent].push(children.roots.entities[child].clone());
            }
        } else {
            for (parent, _, value) in self.rows {
                groups[parent].push(value);
            }
        }
        for (parent, entity) in self.single_rows {
            groups[parent].push(entity);
        }
        for (root, values) in roots.iter_mut().zip(groups) {
            (self.assign)(root, navigation, values)?;
        }
        Ok(())
    }
}

fn assign_one<E: IncludeNavigation<J>, J>(
    root: &mut E,
    nav: &str,
    values: Vec<J>,
) -> Result<(), OrmError> {
    root.set_included_navigation(nav, sql_orm_core::singular_value(nav, values)?)
}

/// Selects the generated navigation setter for a typed relation.
pub trait IncludeCardinality<E, J> {
    #[doc(hidden)]
    fn tracked_edge() -> Option<crate::MappedEdge> {
        None
    }
    #[doc(hidden)]
    fn assign(root: &mut E, name: &str, values: Vec<J>) -> Result<(), OrmError>;
    #[doc(hidden)]
    fn supports(kind: sql_orm_core::NavigationKind) -> bool;
}

impl<E: IncludeNavigation<J>, J> IncludeCardinality<E, J> for crate::ToOne {
    fn assign(root: &mut E, name: &str, values: Vec<J>) -> Result<(), OrmError> {
        assign_one(root, name, values)
    }
    fn supports(kind: sql_orm_core::NavigationKind) -> bool {
        matches!(
            kind,
            sql_orm_core::NavigationKind::BelongsTo | sql_orm_core::NavigationKind::HasOne
        )
    }
}

impl<E: IncludeCollection<J>, J> IncludeCardinality<E, J> for crate::ToMany {
    fn assign(root: &mut E, name: &str, values: Vec<J>) -> Result<(), OrmError> {
        root.set_included_collection(name, values)
    }
    fn supports(kind: sql_orm_core::NavigationKind) -> bool {
        kind == sql_orm_core::NavigationKind::HasMany
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQuery<E> {
    /// Includes a typed relationship or path. Direct relationships can request a left join.
    pub fn include<M>(self, relation: impl IncludeRequest<E, M>) -> DbSetQueryIncludes<E> {
        DbSetQueryIncludes::from_query(self).include(relation)
    }

    /// Loads a path and restricts its final edge while preserving parent rows.
    pub fn include_filtered<M>(
        self,
        path: impl IncludeRequest<E, M>,
        predicate: Predicate,
    ) -> DbSetQueryIncludes<E> {
        self.include(path).filter_included(predicate)
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQueryIncludes<E> {
    #[doc(hidden)]
    pub fn failed(error: OrmError) -> Self {
        let mut graph = Self::from_query(DbSetQuery::new(None, SelectQuery::from_entity::<E>()));
        graph.error = Some(error);
        graph
    }

    pub(in crate::dbset_query) fn from_query(query: DbSetQuery<E>) -> Self {
        Self {
            query,
            paths: Vec::new(),
            active_path: 0,
            active_nested: false,
            error: None,
        }
    }

    /// Adds a navigation path. Shared prefixes and repeated paths use one load.
    pub fn include<M>(mut self, relation: impl IncludeRequest<E, M>) -> Self {
        if self.error.is_none() {
            self.error = relation.add(&mut self).err();
        }
        self
    }

    fn add_typed_path<J, C>(&mut self, relation: crate::Relation<E, J, C>) -> Result<(), OrmError>
    where
        J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    {
        let name = relation.name();
        let alias = relation.alias().unwrap_or(name);
        super::super::validate_include_projection::<E>(&self.query.select_query)?;
        let join = DbSetQuery::<E>::navigation_join(
            self.query.select_query.from,
            relation,
            JoinType::Left,
            Some(alias),
        )?;
        let endpoint = relation.metadata();
        if !C::supports(endpoint.kind) {
            return Err(OrmError::compile(format!(
                "incompatible cardinality for navigation `{name}`"
            )));
        }
        if let Some(index) = self
            .paths
            .iter()
            .position(|p| p.endpoint.rust_field == name && p.alias == alias)
        {
            let path = &self.paths[index];
            if path.endpoint != endpoint || path.target_type != std::any::TypeId::of::<J>() {
                return Err(OrmError::compile(format!(
                    "conflicting mapping for navigation `{name}`"
                )));
            }
            self.active_path = index;
            return Ok(());
        }
        self.query.joined_types.bind_join::<J>(Some(alias));
        self.add_path::<J, C>(endpoint, alias, join)
    }

    fn add_path<
        J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    >(
        &mut self,
        endpoint: &'static NavigationMetadata,
        alias: &'static str,
        join: Join,
    ) -> Result<(), OrmError> {
        let navigation = endpoint.rust_field;
        if self
            .paths
            .iter()
            .any(|p| p.endpoint.rust_field == navigation || p.alias.eq_ignore_ascii_case(alias))
        {
            return Err(OrmError::compile(format!(
                "duplicate include path or alias for `{navigation}` as `{alias}`"
            )));
        }
        self.push_path::<J, C>(endpoint, alias, join);
        Ok(())
    }

    fn push_path<
        J: GraphEntity + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    >(
        &mut self,
        endpoint: &'static NavigationMetadata,
        alias: &'static str,
        join: Join,
    ) {
        self.active_nested = false;
        self.active_path = self.paths.len();
        self.paths.push(Path {
            load: EdgeLoad::Batch,
            target: J::metadata(),
            many: C::supports(sql_orm_core::NavigationKind::HasMany),
            apply_policies: crate::dbset_query::apply_target_policies::<J>,
            target_type: std::any::TypeId::of::<J>(),
            endpoint,
            tracked_edge: C::tracked_edge(),
            alias,
            join,
            prepare: |query, path| {
                query.prepare_relation::<J>(path.endpoint, path.alias, path.join.clone())
            },
            nested: None,
            new_values: || {
                Box::new(Values {
                    single_rows: Vec::new(),
                    seen: Default::default(),
                    rows: Vec::new(),
                    children: None,
                    assign: C::assign,
                })
            },
        });
    }

    /// Loads a path and restricts its final edge while preserving parent rows.
    pub fn include_filtered<M>(
        self,
        path: impl IncludeRequest<E, M>,
        predicate: Predicate,
    ) -> Self {
        self.include(path).filter_included(predicate)
    }

    /// Restricts the last edge of the selected path while preserving its parents.
    pub fn filter_included(mut self, predicate: Predicate) -> Self {
        self.filter_selected_path(predicate);
        self
    }
    fn filter_selected_path(&mut self, predicate: Predicate) {
        if let Some(path) = self.paths.get_mut(self.active_path) {
            if self.active_nested {
                if let Some(nested) = &mut path.nested {
                    nested.filter_selected(predicate);
                }
            } else {
                path.join.on = Predicate::and(vec![path.join.on.clone(), predicate]);
            }
        }
    }
    pub fn filter(mut self, predicate: Predicate) -> Self {
        self.query = self.query.filter(predicate);
        self
    }
    pub fn join(mut self, join: Join) -> Self {
        self.query = self.query.join(join);
        self
    }
    pub fn inner_join<J: Entity>(mut self, on: Predicate) -> Self {
        self.query = self.query.inner_join::<J>(on);
        self
    }
    pub fn left_join<J: Entity>(mut self, on: Predicate) -> Self {
        self.query = self.query.left_join::<J>(on);
        self
    }
    pub fn where_missing<J, C>(
        mut self,
        relation: impl ExistencePath<E, J, C>,
        predicate: Predicate,
    ) -> Result<Self, OrmError> {
        if self.error.is_none() {
            self.query = self.query.where_missing(relation, predicate)?;
        }
        Ok(self)
    }
    pub fn order_by(mut self, order: impl Into<SortExpr>) -> Self {
        self.query = self.query.order_by(order);
        self
    }
    pub fn distinct(mut self) -> Self {
        self.query = self.query.distinct();
        self
    }
    pub fn paginate(mut self, page: PageRequest) -> Self {
        self.check_window();
        self.query = self.query.paginate(page);
        self
    }
    pub fn limit(mut self, n: u64) -> Self {
        self.check_window();
        self.query = self.query.limit(n);
        self
    }
    fn check_window(&mut self) {
        if self.error.is_none() && self.query.select_query.pagination.is_some() {
            self.error = Some(OrmError::compile("typed graph already has a root window"));
        }
    }
    pub fn take(self, n: u64) -> Self {
        self.limit(n)
    }
    pub fn with_deleted(mut self) -> Self {
        self.query = self.query.with_deleted();
        self
    }
    pub fn only_deleted(mut self) -> Self {
        self.query = self.query.only_deleted();
        self
    }
    /// Filters by a generated relation, inferring its target from the descriptor.
    pub fn where_has_relation<J: Entity + SoftDeleteEntity + TenantScopedEntity, C>(
        self,
        relation: impl Into<sql_orm_core::QueryRelation<E, J, C>>,
        filter: Predicate,
    ) -> Result<Self, OrmError> {
        self.where_has(relation, filter)
    }

    pub fn where_has<J, C>(
        mut self,
        relation: impl ExistencePath<E, J, C>,
        predicate: Predicate,
    ) -> Result<Self, OrmError> {
        if self.error.is_none() {
            self.query = self.query.where_has(relation, predicate)?;
        }
        Ok(self)
    }

    fn validate_paths(&self) -> Result<(), OrmError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let root = self.query.select_query.from;
        for path in &self.paths {
            if let Some(nested) = &path.nested {
                nested.validate().map_err(|err| {
                    OrmError::compile(format!(
                        "path `{}`: {}",
                        path.endpoint.rust_field,
                        err.message()
                    ))
                })?;
            }
            if std::iter::once(root)
                // Joined edges share the root SELECT namespace.
                .chain(
                    self.query
                        .select_query
                        .joins
                        .iter()
                        .filter(|_| path.load.joined())
                        .map(|j| j.table),
                )
                .any(|t| t.alias.unwrap_or(t.table).eq_ignore_ascii_case(path.alias))
            {
                return Err(OrmError::compile(format!(
                    "include alias `{}` conflicts with a query source",
                    path.alias
                )));
            }
        }
        Ok(())
    }

    fn loading_joins(&self) -> Result<Vec<Join>, OrmError> {
        self.paths
            .iter()
            .filter(|path| path.load.joined())
            .map(|path| {
                let mut join = path.join.clone();
                (path.apply_policies)(&mut join, self.query.active_tenant.as_ref())?;
                Ok(join)
            })
            .collect()
    }

    fn scalar_input(self) -> Result<(DbSetQuery<E>, bool), OrmError> {
        self.validate_paths()?;
        let joins = self.loading_joins()?;
        let joined = !joins.is_empty();
        let mut query = self.query;
        query.select_query.joins.splice(..0, joins);
        Ok((query, joined))
    }

    /// Counts matching roots when joined eager loads can multiply a root row.
    pub async fn count(self) -> Result<i64, OrmError> {
        // Loading-only LEFT JOINs do not affect an unfiltered count.
        if self.query.select_query.predicate.is_none() && self.query.select_query.joins.is_empty() {
            self.validate_paths()?;
            return self.query.count().await;
        }
        let (query, joined) = self.scalar_input()?;
        if joined {
            let [pk] = E::metadata().primary_key.columns else {
                return Err(OrmError::compile(
                    "joined graph count requires a single-column root key",
                ));
            };
            let key = metadata_column_expr(E::metadata(), query.select_query.from, pk)?;
            return query.count_distinct(key).await;
        }
        query.count().await
    }

    pub async fn count_distinct(self, expr: impl Into<Expr>) -> Result<i64, OrmError> {
        self.scalar_input()?.0.count_distinct(expr).await
    }

    pub async fn exists(self) -> Result<bool, OrmError> {
        self.scalar_input()?.0.exists().await
    }

    pub async fn any(self) -> Result<bool, OrmError> {
        self.exists().await
    }

    pub async fn all(self) -> Result<Vec<sql_orm_core::QueryModel<E>>, OrmError>
    where
        E: GraphEntity,
    {
        Ok(self
            .load(false)
            .await?
            .into_iter()
            .map(E::into_model)
            .collect())
    }
    pub async fn first(self) -> Result<Option<sql_orm_core::QueryModel<E>>, OrmError>
    where
        E: GraphEntity,
    {
        Ok(self.load(true).await?.into_iter().next().map(E::into_model))
    }

    /// Tracks the first root and the exact navigation paths materialized by this query.
    pub async fn first_tracked(self) -> Result<Option<crate::Tracked<E::Record>>, OrmError>
    where
        E: crate::TrackingSource,
    {
        self.validate_paths()?;
        let paths = self.loaded_paths();
        let registry = self
            .query
            .tracking_registry
            .clone()
            .ok_or_else(|| OrmError::compile("tracked queries require a context"))?;
        self.first()
            .await?
            .map(|value| registry.attach_query_result(E::tracking_record(value), paths))
            .transpose()
    }

    /// Compiles the root and dependent batch templates without acquiring a connection.
    pub fn inspect(
        &self,
        terminal: crate::QueryTerminal,
    ) -> Result<crate::QueryInspection, OrmError> {
        if self.single_join(terminal.first()).is_some() {
            return Ok(crate::QueryInspection::single(
                self.query
                    .compile_rows(&self.joined_select()?, terminal.first())?,
            ));
        }
        let plan = self.prepare(terminal.first())?;
        let mut batches = Vec::new();
        for (path, child) in self.paths.iter().zip(&plan.children) {
            if plan.materialize_joins && path.load.joined() {
                for nested in &child.nested {
                    batches.push(nested.inspect()?);
                }
            } else {
                batches.push(child.inspect()?);
            }
        }
        Ok(crate::QueryInspection {
            root: plan.roots.into(),
            batches,
        })
    }

    fn single_join(&self, first: bool) -> Option<&Path<E>> {
        let [path] = self.paths.as_slice() else {
            return None;
        };
        (path.load.joined()
            && path.nested.is_none()
            && !(path.many && (first || self.query.select_query.pagination.is_some())))
        .then_some(path)
    }

    pub(in crate::dbset_query) fn joined_select(&self) -> Result<SelectQuery, OrmError> {
        self.validate_paths()?;
        let mut select = self.query.effective_select_query()?;
        select.joins.splice(..0, self.loading_joins()?);
        let table = select.from;
        select.projection = E::metadata()
            .columns
            .iter()
            .map(|column| {
                SelectProjection::expr_as(
                    Expr::Column(ColumnRef::new(table, column.rust_field, column.column_name)),
                    column.column_name,
                )
            })
            .collect();
        for path in self.paths.iter().filter(|p| p.load.joined()) {
            for column in path.target.columns {
                select.projection.push(SelectProjection::expr_as(
                    Expr::Column(ColumnRef::new(
                        path.join.table,
                        column.rust_field,
                        column.column_name,
                    )),
                    crate::dbset_query::include_column_alias(path.alias, column.column_name),
                ));
            }
        }
        Ok(select)
    }

    async fn load_single(&self, path: &Path<E>, first: bool) -> Result<Vec<E>, OrmError>
    where
        E: GraphEntity,
    {
        let query = self.query.compile_rows(&self.joined_select()?, first)?;
        let shared = self.query.require_connection()?;
        let mut conn = shared.lock().await?;
        let mut roots = Vec::new();
        let mut positions = HashMap::new();
        let mut values = (path.new_values)();
        conn.fetch_all_with_row_limit(query, path.load.limit(), |row| {
            let index = if path.many {
                let key = crate::dbset_query::root_primary_key_values::<E>(&row)?
                    .into_iter()
                    .map(Key::new)
                    .collect::<Result<Vec<_>, _>>()?;
                *positions.entry(key).or_insert(roots.len())
            } else {
                roots.len()
            };
            if index == roots.len() {
                roots.push(E::read_graph_row(&row)?);
            }
            values.collect_single(
                index,
                &row,
                path.alias,
                self.query.tracking_registry.as_ref(),
            )
        })
        .await?;
        values.attach(path.endpoint.rust_field, &mut roots)?;
        Ok(roots)
    }

    pub(super) fn prepare(&self, first: bool) -> Result<GraphPlan, OrmError> {
        let [root_pk] = E::metadata().primary_key.columns else {
            return Err(OrmError::compile(
                "split collection loading requires a single-column root primary key",
            ));
        };
        self.validate_paths()?;
        let window = first || self.query.select_query.pagination.is_some();
        let joined = self.paths.iter().filter(|path| path.load.joined());
        let materialize_joins = joined.clone().next().is_some()
            && !(window
                && (joined.clone().any(|p| p.many) || !self.query.select_query.joins.is_empty()));
        let roots = if materialize_joins {
            self.query.compile_rows(&self.joined_select()?, first)?
        } else {
            let mut select = self.query.select_query.clone();
            select.joins.splice(..0, self.loading_joins()?);
            self.query.prepare_roots(select, root_pk, first)?
        };
        // Each joined collection is bounded independently. The product bounds
        // the physical join; sibling cross products must not consume each other's limits.
        let mut limits = joined.filter(|p| p.many).map(|p| p.load.limit()).peekable();
        let row_limit = if limits.peek().is_some() {
            limits.try_fold(1usize, |product, limit| product.checked_mul(limit?))
        } else {
            None
        };
        let children = self.child_plans()?;
        Ok(GraphPlan {
            roots,
            children,
            root_pk,
            materialize_joins,
            row_limit,
        })
    }

    fn child_plans(&self) -> Result<Vec<ChildPlan>, OrmError> {
        self.paths
            .iter()
            .map(|p| {
                let mut plan = (p.prepare)(&self.query, p)?;
                if let Some(nested) = &p.nested {
                    plan.nested = nested.plans().map_err(|err| {
                        OrmError::compile(format!(
                            "path `{}`: {}",
                            p.endpoint.rust_field,
                            err.message()
                        ))
                    })?;
                }
                Ok(plan)
            })
            .collect()
    }

    pub(super) async fn load(self, first: bool) -> Result<Vec<E>, OrmError>
    where
        E: GraphEntity,
    {
        if let Some(path) = self.single_join(first) {
            return self.load_single(path, first).await;
        }
        let plan = self.prepare(first)?;
        let shared = self.query.require_connection()?;
        let mut conn = shared.lock().await?;
        let mut roots = SplitRoots::new(Vec::new());
        let mut loaded = self.empty_paths(plan.children);
        conn.fetch_all_with_row_limit(
            plan.roots,
            plan.row_limit.filter(|_| plan.materialize_joins),
            |row| {
                let index = roots.insert(
                    Key::new(row.get_required(plan.root_pk)?)?,
                    E::read_graph_row(&row)?,
                );
                if plan.materialize_joins {
                    for (path, data) in self.paths.iter().zip(&mut loaded) {
                        if path.load.joined() {
                            data.values.collect_joined(
                                index,
                                &row,
                                path.alias,
                                path.load.limit().filter(|_| path.many),
                                self.query.tracking_registry.as_ref(),
                            )?;
                        }
                    }
                }
                Ok(())
            },
        )
        .await?;
        self.fetch_batches(&mut conn, &roots, &mut loaded, plan.materialize_joins)
            .await?;
        while self.next_level(&mut conn, &mut loaded).await? {}
        for path in loaded {
            path.values.attach(path.name, &mut roots.entities)?;
        }
        Ok(roots.entities)
    }

    async fn next_level(
        &self,
        conn: &mut SharedConnectionGuard<'_>,
        loaded: &mut Vec<LoadedPath<E>>,
    ) -> Result<bool, OrmError> {
        let mut advanced = false;
        for (path, data) in self.paths.iter().zip(loaded) {
            if let Some(graph) = path.nested.as_deref() {
                advanced |= data
                    .values
                    .next_level(graph, &mut data.plan.nested, conn)
                    .await?;
            }
        }
        Ok(advanced)
    }

    async fn fetch_paths(
        &self,
        conn: &mut SharedConnectionGuard<'_>,
        roots: &SplitRoots<E>,
        plans: Vec<ChildPlan>,
    ) -> Result<Vec<LoadedPath<E>>, OrmError> {
        let mut loaded = self.empty_paths(plans);
        self.fetch_batches(conn, roots, &mut loaded, false).await?;
        Ok(loaded)
    }

    fn empty_paths(&self, plans: Vec<ChildPlan>) -> Vec<LoadedPath<E>> {
        self.paths
            .iter()
            .zip(plans)
            .map(|(path, plan)| LoadedPath {
                name: path.endpoint.rust_field,
                values: (path.new_values)(),
                plan,
            })
            .collect()
    }

    async fn fetch_batches(
        &self,
        conn: &mut SharedConnectionGuard<'_>,
        roots: &SplitRoots<E>,
        loaded: &mut [LoadedPath<E>],
        materialized_joins: bool,
    ) -> Result<(), OrmError> {
        for (path, data) in self.paths.iter().zip(loaded) {
            if materialized_joins && path.load.joined() {
                continue;
            }
            let plan = &data.plan;
            for keys in roots.keys.chunks(plan.batch_size) {
                let child = self
                    .query
                    .joined_types
                    .compile_select(&plan.child_batch(keys))?;
                conn.fetch_all_with(child, |row| {
                    let key = Key::new(row.get_required("parent_key")?)?;
                    let index = roots
                        .positions
                        .get(&key)
                        .ok_or_else(|| OrmError::mapping("unexpected parent key in split batch"))?;
                    data.values.collect(
                        *index,
                        &row,
                        plan.child_pk,
                        self.query.tracking_registry.as_ref(),
                    )
                })
                .await?;
            }
        }
        Ok(())
    }
}
