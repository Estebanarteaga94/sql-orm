use super::*;
use crate::{
    DbSetQuery, DbSetQueryIncludeOne, IncludeNavigation, PageRequest, TrackingRegistryHandle,
};
use sql_orm_query::{Join, SortExpr};
use sql_orm_tiberius::MssqlRow;

/// Loads independent navigations of a common root using one batched read per path
/// and batch of root keys. A graph is returned only after every read succeeds.
pub struct DbSetQueryIncludes<E: Entity> {
    pub(super) query: DbSetQuery<E>,
    paths: Vec<Path<E>>,
    active_path: usize,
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
    new_values: fn() -> Box<dyn RelatedValues<E>>,
}

impl<E: Entity> Clone for DbSetQueryIncludes<E> {
    fn clone(&self) -> Self {
        Self {
            query: self.query.clone(),
            paths: self.paths.clone(),
            active_path: self.active_path,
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
        }
    }
}

trait RelatedValues<E>: Send + Sync {
    fn collect(
        &mut self,
        index: usize,
        row: &MssqlRow<'_>,
        pk: &str,
        tracking: Option<&TrackingRegistryHandle>,
    ) -> Result<(), OrmError>;
    fn attach(&mut self, navigation: &str, roots: &mut [E]) -> Result<(), OrmError>;
}

type Attach<E, J> = fn(&mut E, &str, Vec<J>) -> Result<(), OrmError>;
struct Values<E, J> {
    groups: HashMap<usize, Vec<J>>,
    assign: Attach<E, J>,
}

impl<E: Entity, J: Entity + FromRow + Clone> RelatedValues<E> for Values<E, J> {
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
        let value = identity_mapped_navigation_value(
            tracking,
            Some(child.get_required(pk)?),
            J::from_row(&child)?,
        );
        self.groups.entry(index).or_default().push(value);
        Ok(())
    }
    fn attach(&mut self, navigation: &str, roots: &mut [E]) -> Result<(), OrmError> {
        for (index, root) in roots.iter_mut().enumerate() {
            (self.assign)(
                root,
                navigation,
                self.groups.remove(&index).unwrap_or_default(),
            )?;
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
    pub fn with<J, C>(self, relation: crate::Relation<E, J, C>) -> DbSetQueryIncludes<E>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    {
        DbSetQueryIncludes::new(self).with(relation)
    }
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> DbSetQueryIncludes<E> {
    fn new(query: DbSetQuery<E>) -> Self {
        Self {
            query,
            paths: Vec::new(),
            active_path: 0,
            typed: false,
            error: None,
        }
    }

    /// Appends a direct relation. Reusing the descriptor selects its existing load.
    pub fn with<J, C>(mut self, relation: crate::Relation<E, J, C>) -> Self
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    {
        self.typed = true;
        if self.error.is_none() {
            self.error = self.add_typed_path(relation).err();
        }
        self
    }

    fn add_typed_path<J, C>(&mut self, relation: crate::Relation<E, J, C>) -> Result<(), OrmError>
    where
        J: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, J>,
    {
        let name = relation.name();
        super::super::validate_include_projection::<E>(&self.query.select_query)?;
        let join = DbSetQuery::<E>::navigation_join::<J>(
            self.query.select_query.from,
            name,
            JoinType::Left,
            Some(name),
        )?;
        if !C::supports(relation.metadata().kind) {
            return Err(OrmError::compile(format!(
                "incompatible cardinality for navigation `{name}`"
            )));
        }
        if let Some(index) = self
            .paths
            .iter()
            .position(|p| p.navigation == name && p.alias == name)
        {
            self.active_path = index;
            return Ok(());
        }
        self.query.joined_types.bind_join::<J>(Some(name));
        self.add_path::<J, C>(name, name, join)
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
        self.active_path = self.paths.len();
        self.paths.push(Path {
            navigation,
            alias,
            join,
            prepare: |query, path| {
                query.prepare_relation::<J>(path.navigation, path.alias, path.join.clone())
            },
            new_values: || {
                Box::new(Values {
                    groups: HashMap::new(),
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

    /// Restricts the last included relationship while preserving the root.
    pub fn filter_included(mut self, predicate: Predicate) -> Self {
        if let Some(path) = self.paths.get_mut(self.active_path) {
            path.join.on = Predicate::and(vec![path.join.on.clone(), predicate]);
        }
        self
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
        self.where_has::<J>(relation.name(), filter)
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
            if std::iter::once(root)
                .chain(self.query.select_query.joins.iter().map(|j| j.table))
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
        let children = self
            .paths
            .iter()
            .map(|p| (p.prepare)(&self.query, p))
            .collect::<Result<_, _>>()?;
        Ok(GraphPlan {
            roots,
            children,
            root_pk,
        })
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
        for (path, plan) in self.paths.iter().zip(plan.children) {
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
            values.attach(path.navigation, &mut roots.entities)?;
        }
        Ok(roots.entities)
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
    pub fn with<K, C>(self, relation: crate::Relation<E, K, C>) -> DbSetQueryIncludes<E>
    where
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, K>,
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
    pub(super) fn into_graph(mut self) -> DbSetQueryIncludes<E> {
        let join = self
            .query
            .select_query
            .joins
            .remove(self.include_join_index);
        let mut graph = DbSetQueryIncludes::new(self.query);
        graph.push_path::<J, crate::ToMany>(self.navigation, self.alias, join);
        graph
    }

    /// Adds a typed sibling to an existing include.
    pub fn with<K, C>(self, relation: crate::Relation<E, K, C>) -> DbSetQueryIncludes<E>
    where
        K: Entity + FromRow + Clone + SoftDeleteEntity + TenantScopedEntity,
        C: IncludeCardinality<E, K>,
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
