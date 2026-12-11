mod relation_path;
use super::*;
use crate::context::SharedConnectionGuard;
use crate::{
    DbSetQuery, DbSetQueryIncludeOne, IncludeNavigation, PageRequest, TrackingRegistryHandle,
};
pub use relation_path::{IncludePath, Then};
use sql_orm_query::{Join, SortExpr};
use sql_orm_tiberius::MssqlRow;
use std::{any::Any, future::Future, pin::Pin};

/// Loads a tree of navigations in key batches, one level at a time.
/// Returns the graph after every batch and relationship assignment succeeds.
pub struct DbSetQueryIncludes<E: Entity> {
    pub(super) query: DbSetQuery<E>,
    paths: Vec<Path<E>>,
    active_path: usize,
    active_nested: bool,
    typed: bool,
    error: Option<OrmError>,
}

pub(super) struct GraphPlan {
    pub(super) roots: CompiledQuery,
    pub(super) children: Vec<ChildPlan>,
    root_pk: &'static str,
}

struct Path<E: Entity> {
    navigation: &'static str,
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
            typed: self.typed,
            error: self.error.clone(),
        }
    }
}

impl<E: Entity> Clone for Path<E> {
    fn clone(&self) -> Self {
        Self {
            navigation: self.navigation,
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
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> NestedGraph for DbSetQueryIncludes<E> {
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
    nested_plans: Vec<ChildPlan>,
}

trait RelatedValues<E>: Send + Sync {
    fn collect(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        pk: &str,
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
    rows: Vec<(usize, Key, J)>,
    children: Option<LoadedChildren<J>>,
    assign: Attach<E, J>,
}

impl<E: Entity, J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity>
    RelatedValues<E> for Values<E, J>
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
        let value =
            identity_mapped_navigation_value(tracking, Some(key.0.clone()), J::from_row(&child)?);
        self.rows.push((index, key, value));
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
        for (root, values) in roots.iter_mut().zip(groups) {
            (self.assign)(root, navigation, values)?;
        }
        Ok(())
    }
}

fn assign_one<E: IncludeNavigation<J>, J>(
    root: &mut E,
    nav: &str,
    mut values: Vec<J>,
) -> Result<(), OrmError> {
    if values.len() > 1 {
        return Err(OrmError::mapping(format!(
            "multiple rows for singular navigation `{nav}`"
        )));
    }
    root.set_included_navigation(nav, values.pop())
}

/// Selects the generated navigation setter for a typed relation.
pub trait IncludeCardinality<E, J> {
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
    /// Loads a named relation in batches after reading the filtered roots.
    pub fn with<J, C>(
        self,
        relation: impl IncludePath<E, Target = J, Cardinality = C>,
    ) -> DbSetQueryIncludes<E>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        DbSetQueryIncludes::new(self).with(relation)
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQueryIncludes<E> {
    #[doc(hidden)]
    pub fn failed(error: OrmError) -> Self {
        let mut graph = Self::new(DbSetQuery::new(None, SelectQuery::from_entity::<E>()));
        graph.error = Some(error);
        graph.typed = true;
        graph
    }

    fn new(query: DbSetQuery<E>) -> Self {
        Self {
            query,
            paths: Vec::new(),
            active_path: 0,
            active_nested: false,
            typed: false,
            error: None,
        }
    }

    /// Adds a navigation path. Shared prefixes and repeated paths use one load.
    pub fn with<J, C>(mut self, relation: impl IncludePath<E, Target = J, Cardinality = C>) -> Self
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.typed = true;
        if self.error.is_none() {
            self.error = relation.register(&mut self, None).err();
        }
        self
    }

    fn add_typed_path<J, C>(&mut self, relation: crate::Relation<E, J, C>) -> Result<(), OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    {
        let name = relation.name();
        let alias = relation.alias().unwrap_or(name);
        super::super::validate_include_projection::<E>(&self.query.select_query)?;
        let join = DbSetQuery::<E>::navigation_join::<J>(
            self.query.select_query.from,
            name,
            JoinType::Left,
            Some(alias),
        )?;
        if !C::supports(relation.metadata().kind) {
            return Err(OrmError::compile(format!(
                "incompatible cardinality for navigation `{name}`"
            )));
        }
        if let Some(index) = self
            .paths
            .iter()
            .position(|p| p.navigation == name && p.alias == alias)
        {
            self.active_path = index;
            return Ok(());
        }
        self.query.joined_types.bind_join::<J>(Some(alias));
        self.add_path::<J, C>(name, alias, join)
    }

    fn add_path<
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    >(
        &mut self,
        navigation: &'static str,
        alias: &'static str,
        join: Join,
    ) -> Result<(), OrmError> {
        if self
            .paths
            .iter()
            .any(|p| p.navigation == navigation || p.alias.eq_ignore_ascii_case(alias))
        {
            return Err(OrmError::compile(format!(
                "duplicate include path or alias for `{navigation}` as `{alias}`"
            )));
        }
        self.push_path::<J, C>(navigation, alias, join);
        Ok(())
    }

    fn push_path<
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    >(
        &mut self,
        navigation: &'static str,
        alias: &'static str,
        join: Join,
    ) {
        self.active_nested = false;
        self.active_path = self.paths.len();
        self.paths.push(Path {
            navigation,
            alias,
            join,
            prepare: |query, path| {
                query.prepare_relation::<J>(path.navigation, path.alias, path.join.clone())
            },
            nested: None,
            new_values: || {
                Box::new(Values {
                    rows: Vec::new(),
                    children: None,
                    assign: C::assign,
                })
            },
        });
    }

    pub fn include<J>(self, navigation: &'static str) -> Result<Self, OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        E: IncludeNavigation<J>,
    {
        self.include_as::<J>(navigation, navigation)
    }
    pub fn include_as<J>(
        mut self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<Self, OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        E: IncludeNavigation<J>,
    {
        let mut one = self.query.include_as::<J>(navigation, alias)?;
        let join = one.query.select_query.joins.remove(one.include_join_index);
        self.query = one.query;
        self.add_path::<J, crate::ToOne>(navigation, alias, join)?;
        Ok(self)
    }
    pub fn include_many<J>(self, navigation: &'static str) -> Result<Self, OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        E: IncludeCollection<J>,
    {
        self.include_many_as::<J>(navigation, navigation)
    }
    pub fn include_many_as<J>(
        mut self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<Self, OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        E: IncludeCollection<J>,
    {
        let mut many = self.query.include_many_as::<J>(navigation, alias)?;
        let join = many
            .query
            .select_query
            .joins
            .remove(many.include_join_index);
        self.query = many.query;
        self.add_path::<J, crate::ToMany>(navigation, alias, join)?;
        Ok(self)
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
    pub fn where_missing<J: Entity + SoftDeleteEntity + TenantScopedEntity>(
        mut self,
        nav: &'static str,
        predicate: Predicate,
    ) -> Result<Self, OrmError> {
        self.query = self.query.where_missing::<J>(nav, predicate)?;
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
        if self.typed && self.error.is_none() && self.query.select_query.pagination.is_some() {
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
        relation: crate::Relation<E, J, C>,
        filter: Predicate,
    ) -> Result<Self, OrmError> {
        let mut graph = self;
        graph.query = graph.query.where_has_relation(relation, filter)?;
        Ok(graph)
    }

    pub fn where_has<J: Entity + SoftDeleteEntity + TenantScopedEntity>(
        mut self,
        nav: &'static str,
        predicate: Predicate,
    ) -> Result<Self, OrmError> {
        self.query = self.query.where_has::<J>(nav, predicate)?;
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
                    OrmError::compile(format!("path `{}`: {}", path.navigation, err.message()))
                })?;
            }
            if std::iter::once(root)
                // A typed include reads its edge in a separate statement.
                // Only its parent table shares that scope.
                .chain(
                    self.query
                        .select_query
                        .joins
                        .iter()
                        .filter(|_| !self.typed)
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

    /// Counts matching rows before pagination, retaining explicit joins.
    pub async fn count(self) -> Result<i64, OrmError> {
        self.validate_paths()?;
        self.query.count().await
    }

    pub async fn count_distinct(self, expr: impl Into<Expr>) -> Result<i64, OrmError> {
        self.validate_paths()?;
        self.query.count_distinct(expr).await
    }

    pub async fn exists(self) -> Result<bool, OrmError> {
        self.validate_paths()?;
        self.query.exists().await
    }

    pub async fn any(self) -> Result<bool, OrmError> {
        self.exists().await
    }

    pub async fn all(self) -> Result<Vec<E>, OrmError>
    where
        E: FromRow,
    {
        self.load(false).await
    }
    pub async fn first(self) -> Result<Option<E>, OrmError>
    where
        E: FromRow,
    {
        Ok(self.load(true).await?.into_iter().next())
    }

    /// Compiles the root and dependent batch templates without acquiring a connection.
    pub fn inspect(
        &self,
        terminal: crate::QueryTerminal,
    ) -> Result<crate::QueryInspection, OrmError> {
        let plan = self.prepare(terminal.first())?;
        Ok(crate::QueryInspection {
            root: plan.roots.into(),
            batches: plan
                .children
                .iter()
                .map(ChildPlan::inspect)
                .collect::<Result<_, _>>()?,
        })
    }

    pub(super) fn prepare(&self, first: bool) -> Result<GraphPlan, OrmError> {
        let [root_pk] = E::metadata().primary_key.columns else {
            return Err(OrmError::compile(
                "split collection loading requires a single-column root primary key",
            ));
        };
        self.validate_paths()?;
        let roots = self
            .query
            .prepare_roots(self.query.select_query.clone(), root_pk, first)?;
        let children = self.child_plans()?;
        Ok(GraphPlan {
            roots,
            children,
            root_pk,
        })
    }

    fn child_plans(&self) -> Result<Vec<ChildPlan>, OrmError> {
        self.paths
            .iter()
            .map(|p| {
                let mut plan = (p.prepare)(&self.query, p)?;
                if let Some(nested) = &p.nested {
                    plan.nested = nested.plans().map_err(|err| {
                        OrmError::compile(format!("path `{}`: {}", p.navigation, err.message()))
                    })?;
                }
                Ok(plan)
            })
            .collect()
    }

    pub(super) async fn load(self, first: bool) -> Result<Vec<E>, OrmError>
    where
        E: FromRow,
    {
        let plan = self.prepare(first)?;
        let shared = self.query.require_connection()?;
        let mut conn = shared.lock().await?;
        let rows = conn
            .fetch_all_with(plan.roots, |row| {
                Ok((
                    Key::new(row.get_required(plan.root_pk)?)?,
                    E::from_row(&row)?,
                ))
            })
            .await?;
        let mut roots = SplitRoots::new(rows);
        let mut loaded = self.fetch_paths(&mut conn, &roots, plan.children).await?;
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
                    .next_level(graph, &mut data.nested_plans, conn)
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
        let mut loaded = Vec::with_capacity(plans.len());
        for (path, plan) in self.paths.iter().zip(plans) {
            let mut values = (path.new_values)();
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
                    values.collect(
                        *index,
                        &row,
                        plan.child_pk,
                        self.query.tracking_registry.as_ref(),
                    )
                })
                .await?;
            }
            loaded.push(LoadedPath {
                name: path.navigation,
                values,
                nested_plans: plan.nested,
            });
        }
        Ok(loaded)
    }
}

impl<E, J> DbSetQueryIncludeOne<E, J>
where
    E: Entity + IncludeNavigation<J> + SoftDeleteEntity + TenantScopedEntity,
    J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
{
    pub(super) fn into_graph(mut self) -> DbSetQueryIncludes<E> {
        let join = self
            .query
            .select_query
            .joins
            .remove(self.include_join_index);
        let mut graph = DbSetQueryIncludes::new(self.query);
        graph.push_path::<J, crate::ToOne>(self.navigation, self.alias, join);
        graph
    }

    /// Adds a typed sibling to an existing include.
    pub fn with<K, C>(
        self,
        relation: impl IncludePath<E, Target = K, Cardinality = C>,
    ) -> DbSetQueryIncludes<E>
    where
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().with(relation)
    }

    pub fn include<K>(self, navigation: &'static str) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeNavigation<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include::<K>(navigation)
    }
    pub fn include_as<K>(
        self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeNavigation<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_as::<K>(navigation, alias)
    }
    pub fn include_many<K>(
        self,
        navigation: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeCollection<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_many::<K>(navigation)
    }
    pub fn include_many_as<K>(
        self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeCollection<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_many_as::<K>(navigation, alias)
    }
}

impl<E, J> DbSetQueryIncludeMany<E, J>
where
    E: Entity + IncludeCollection<J> + SoftDeleteEntity + TenantScopedEntity,
    J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
{
    fn split_graph(
        mut query: DbSetQuery<E>,
        index: usize,
        navigation: &'static str,
        alias: &'static str,
    ) -> DbSetQueryIncludes<E> {
        let join = query.select_query.joins.remove(index);
        let mut graph = DbSetQueryIncludes::new(query);
        graph.push_path::<J, crate::ToMany>(navigation, alias, join);
        graph
    }

    pub(super) fn into_graph(self) -> DbSetQueryIncludes<E> {
        Self::split_graph(
            self.query,
            self.include_join_index,
            self.navigation,
            self.alias,
        )
    }

    pub fn inspect(
        &self,
        terminal: crate::QueryTerminal,
    ) -> Result<crate::QueryInspection, OrmError> {
        if terminal.first() || self.uses_split_for_all() {
            return Self::split_graph(
                self.query.clone(),
                self.include_join_index,
                self.navigation,
                self.alias,
            )
            .inspect(terminal);
        }
        Ok(crate::QueryInspection::single(
            self.query
                .compile_rows(&self.effective_select_query()?, false)?,
        ))
    }

    /// Adds a typed sibling to an existing include.
    pub fn with<K, C>(
        self,
        relation: impl IncludePath<E, Target = K, Cardinality = C>,
    ) -> DbSetQueryIncludes<E>
    where
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().with(relation)
    }

    pub fn include<K>(self, navigation: &'static str) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeNavigation<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include::<K>(navigation)
    }
    pub fn include_as<K>(
        self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeNavigation<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_as::<K>(navigation, alias)
    }
    pub fn include_many<K>(
        self,
        navigation: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeCollection<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_many::<K>(navigation)
    }
    pub fn include_many_as<K>(
        self,
        navigation: &'static str,
        alias: &'static str,
    ) -> Result<DbSetQueryIncludes<E>, OrmError>
    where
        E: IncludeCollection<K>,
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
    {
        self.into_graph().include_many_as::<K>(navigation, alias)
    }
}
