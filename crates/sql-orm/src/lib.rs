//! Public API surface for the SQL Server code-first ORM.
//!
//! The [ORM guide](https://github.com/Estebanarteaga94/sql-orm/blob/main/docs/README.md)
//! covers installation, mapping, queries and persistence. See the
//! [version reference](https://github.com/Estebanarteaga94/sql-orm/blob/main/docs/version-compatibility.md)
//! when choosing between the published package and a development checkout.
//!
//! Import [`prelude`] to define a [`DbContext`] and compose typed queries.
//! Use [`DbSet`] for entities declared with the `Entity` derive. To keep domain
//! structs in an independent crate, declare an [`entity_mapping`] in infrastructure
//! and register its [`MappedDbSet`] in the same context.
//!
//! Start with `.query()`, add predicates and navigation paths, then execute
//! `.all().await?` or `.first().await?`. [`query!`] also constructs a deferred
//! query. Use `first_tracked()` and `save_changes()` when editing a loaded graph.
//! [`migrate`] provides schema snapshots and migration operations for both mapping styles.

extern crate self as sql_orm;

mod active_record;
mod added_graph;
mod audit_runtime;
mod context;
mod entry;
pub use entry::{EntityEntry, EntrySource};
mod mapped_set;
mod mapped_tracking;
pub use added_graph::MappedEdge;
mod tracking_sets;
pub use mapped_set::{MappedDbSet, MappingReadPolicies, WritableMapping};
pub use mapped_tracking::{MappedRecord, RegisterMappedSet, TrackingMapping, TrackingSource};
pub use tracking_sets::TrackingSets;
mod insert_graph;
pub use insert_graph::InsertInput;
#[doc(hidden)]
pub use insert_graph::InsertPlan;
mod dbset_query;
mod page_request;
mod predicate_composition;
mod query_alias;
#[cfg(test)]
mod query_operand_types;
mod query_order;
mod query_predicates;
mod query_projection;
mod raw_sql;
mod soft_delete_runtime;
mod tracking;
#[doc(hidden)]
pub use added_graph::{AddedGraph, LoadedPaths, RestoreCollection};
mod typed_fields;

pub use sql_orm_core as core;
pub use sql_orm_macros as macros;
pub use sql_orm_macros::entity_mapping;

/// Builds deferred entity graphs, joined DTOs and grouped reports with typed fields.
/// See the [query builder contract](DbSetQuery) for an example.
#[macro_export]
macro_rules! query {
    ($($input:tt)*) => { $crate::macros::__query!($crate; $($input)*) };
}
#[cfg(feature = "static-sql")]
pub use sql_orm_macros::sql;
pub use sql_orm_migrate as migrate;
pub use sql_orm_query as query;
pub use sql_orm_sqlserver as sqlserver;
pub use sql_orm_tiberius as tiberius;
pub use tokio;

pub use active_record::{
    ActiveRecord, EntityPersist, EntityPersistMode, EntityPrimaryKey, PersistedKey,
};
pub use audit_runtime::{
    AuditContext, AuditOperation, AuditProvider, AuditRequestValues, AuditValues,
    resolve_audit_values,
};
#[cfg(feature = "pool-bb8")]
pub use context::connect_shared_from_pool;
pub use context::{
    ActiveTenant, DbContext, DbContextEntitySet, DbSet, SharedConnection, connect_shared,
    connect_shared_with_config, connect_shared_with_options,
};
pub use dbset_query::{
    AggregateProjections, BatchInspection, ComposedQuery, DbSetGroupedQuery, DbSetQuery,
    DbSetQueryIncludes, Dto, ExistencePath, GroupByExpressions, IncludeCardinality, IncludePath,
    IncludeRequest, InspectedStatement, JoinedRelation, QueryInspection, QueryPath, QueryTerminal,
    RelationLoadExt, Then, Unselected,
};
pub use page_request::PageRequest;
pub use predicate_composition::PredicateCompositionExt;
pub use query_alias::{AliasedEntityColumn, EntityColumnAliasExt};
pub use query_order::{EntityColumnOrderExt, ScalarExprExt};
pub use query_predicates::EntityColumnPredicateExt;
pub use query_projection::SelectProjections;
pub use raw_sql::{QueryHint, RawCommand, RawParam, RawParams, RawQuery, RawSqlExecution};
pub use soft_delete_runtime::{
    SoftDeleteContext, SoftDeleteOperation, SoftDeleteProvider, SoftDeleteRequestValues,
    SoftDeleteValues,
};
pub use sql_orm_core::{
    DerivedMapping, EntityBuilder, EntityConfiguration, EntityFields, EntityMapping,
    EntityMetadata, Field, MappedField, NavigationKind, NavigationMetadata, Relation, Sql,
    SqlDefault, ToMany, ToOne, ValueConverter,
};
pub use sql_orm_query::{
    AggregateExpr, AggregateOrderBy, AggregatePredicate, AggregateProjection, QueryExecution,
    SqlFunction,
};
pub use sql_orm_tiberius::{
    MssqlConnectionConfig, MssqlHealthCheckOptions, MssqlHealthCheckQuery, MssqlOperationalOptions,
    MssqlParameterLogMode, MssqlPoolBackend, MssqlPoolOptions, MssqlRetryOptions,
    MssqlSlowQueryOptions, MssqlTimeoutOptions, MssqlTracingOptions,
};
#[cfg(feature = "pool-bb8")]
pub use sql_orm_tiberius::{MssqlPool, MssqlPoolBuilder, MssqlPooledConnection};
pub use tracking::{EntityState, Tracked};
#[doc(hidden)]
pub use tracking::{
    RelationshipCommand, RelationshipReconciliationPlan, SaveChangesOperationPlan,
    TrackedEntityRegistration, TrackingRegistry, TrackingRegistryHandle,
    save_changes_operation_plan,
};
pub use typed_fields::{
    ConvertedFieldPredicateExt, FieldOperand, FieldPredicateExt, NullableFieldExt, NumericFieldExt,
    TextFieldExt,
};

/// Provides entity metadata for code-first migration snapshot generation.
///
/// `#[derive(DbContext)]` implements this trait for application contexts by
/// returning the metadata for every `DbSet<T>` declared on the context.
pub trait MigrationModelSource {
    /// Returns the static metadata for all entities owned by the context.
    fn entity_metadata() -> &'static [&'static EntityMetadata];
}

/// Runtime metadata hook for entities that declare `#[orm(audit = Audit)]`.
///
/// The derive macro implements this for every entity. Entities without audit
/// policy return `None`; audited entities return the audit-owned columns as an
/// `EntityPolicyMetadata` view without changing the normal entity metadata
/// shape used by snapshots, diffs, and DDL.
pub trait AuditEntity: core::Entity {
    /// Returns audit-owned columns for this entity when audit is enabled.
    fn audit_policy() -> Option<core::EntityPolicyMetadata>;
}

/// Runtime metadata hook for entities that declare
/// `#[orm(soft_delete = SoftDelete)]`.
///
/// The public delete/read behavior lives in the `sql-orm` crate. Lower
/// layers still see ordinary columns and ordinary query/update AST nodes.
pub trait SoftDeleteEntity: core::Entity {
    /// Returns soft-delete-owned columns for this entity when enabled.
    fn soft_delete_policy() -> Option<core::EntityPolicyMetadata>;
}

/// Runtime value shape for the active tenant configured on a context.
///
/// `#[derive(TenantContext)]` implements this trait for user-defined structs
/// with exactly one field. The field defines both the tenant column name and
/// the SQL value used by tenant-scoped reads and writes.
pub trait TenantContext: core::EntityPolicy {
    /// Physical column name used by tenant-scoped entities.
    const COLUMN_NAME: &'static str;

    /// Converts the active tenant value into the SQL value compared in queries.
    fn tenant_value(&self) -> core::SqlValue;
}

/// Runtime metadata hook for entities that opt into tenant scoping.
///
/// Entities without `#[orm(tenant = CurrentTenant)]` return `None` and remain
/// cross-tenant even when a context has an active tenant configured.
pub trait TenantScopedEntity: core::Entity {
    /// Returns tenant-owned column metadata for tenant-scoped entities.
    fn tenant_policy() -> Option<core::EntityPolicyMetadata>;
}

/// Contract generated for entities that can receive an included single
/// navigation value.
///
/// This is used by `DbSetQuery::include(relation)` for `belongs_to` and
/// `has_one` navigations. Collection includes use a different loading strategy
/// and are intentionally not part of this contract.
pub trait IncludeNavigation<T>: core::Entity {
    /// Attaches a loaded navigation value to the field named by `navigation`.
    fn set_included_navigation(
        &mut self,
        navigation: &str,
        value: Option<T>,
    ) -> Result<(), core::OrmError>;
}

/// Contract generated for entities that can receive an included collection
/// navigation value.
///
/// This is used by `DbSetQuery::include(relation)` for `has_many`
/// navigations. The query layer groups duplicate root rows before assigning
/// the loaded collection.
pub trait IncludeCollection<T>: core::Entity {
    /// Attaches loaded collection values to the field named by `navigation`.
    fn set_included_collection(
        &mut self,
        navigation: &str,
        values: Vec<T>,
    ) -> Result<(), core::OrmError>;
}

#[doc(hidden)]
pub trait RelationshipMutationSource: core::Entity {
    const HAS_ADDED_COLLECTIONS: bool = false;
    fn stage_added_collections(
        &mut self,
        _graph: &mut AddedGraph<'_>,
        _id: usize,
    ) -> Result<Vec<RestoreCollection<Self>>, core::OrmError> {
        Ok(Vec::new())
    }

    fn merge_graph_edits(&mut self, original: &Self, canonical: Self) -> Result<(), core::OrmError>
    where
        Self: EntityPersist,
    {
        if Self::has_persisted_changes(original, &canonical)
            && Self::has_persisted_changes(self, &canonical)
        {
            return Err(core::OrmError::compile(
                "conflicting edits to the same tracked identity",
            ));
        }
        Ok(())
    }
    fn stage_loaded_edits(
        &mut self,
        _original: &mut Self,
        _paths: &LoadedPaths,
        _graph: &mut AddedGraph<'_>,
        _id: usize,
    ) -> Result<Vec<RestoreCollection<Self>>, core::OrmError> {
        Ok(Vec::new())
    }

    fn relationship_change_batches(&self) -> Vec<RelationshipMutationBatch> {
        Vec::new()
    }

    fn clear_relationship_changes(&mut self) {}

    fn pending_relationship_change_count(&self) -> usize {
        self.relationship_change_batches()
            .iter()
            .map(RelationshipMutationBatch::len)
            .sum()
    }
}

/// Captured mutation for a single navigation wrapper.
///
/// These values are an internal stepping stone for future graph persistence.
/// Loading APIs do not produce them; only explicit relationship mutation APIs
/// on navigation wrappers do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipNavigationChange<T> {
    /// The single navigation value was explicitly replaced.
    Set {
        /// Value held before the explicit mutation.
        previous: Option<T>,
        /// Value held after the explicit mutation.
        current: Option<T>,
    },
}

/// Captured mutation for a collection navigation wrapper.
///
/// These values describe user intent at wrapper level. They are not SQL and are
/// not executed by `save_changes()` until a later relationship planner task
/// reconciles them with tracked entity state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipCollectionChange<T> {
    /// A dependent value was explicitly appended to the collection.
    Added(T),
    /// A dependent value was explicitly removed from the collection.
    Removed(T),
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipMutationBatch {
    navigation: &'static NavigationMetadata,
    changes: Vec<RelationshipMutationIdentityChange>,
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipMutationIdentityChange {
    Navigation(RelationshipNavigationIdentityChange),
    Collection(RelationshipCollectionIdentityChange),
}

#[doc(hidden)]
impl RelationshipMutationBatch {
    pub fn new(
        navigation: &'static NavigationMetadata,
        changes: Vec<RelationshipMutationIdentityChange>,
    ) -> Self {
        Self {
            navigation,
            changes,
        }
    }

    pub const fn navigation(&self) -> &'static NavigationMetadata {
        self.navigation
    }

    pub fn changes(&self) -> &[RelationshipMutationIdentityChange] {
        &self.changes
    }

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelationshipTrackedIdentity {
    registration_id: usize,
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipNavigationIdentityChange {
    Set {
        previous: Option<RelationshipTrackedIdentity>,
        current: Option<RelationshipTrackedIdentity>,
    },
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipCollectionIdentityChange {
    Added(Option<RelationshipTrackedIdentity>),
    Removed(Option<RelationshipTrackedIdentity>),
}

#[doc(hidden)]
impl RelationshipTrackedIdentity {
    pub fn from_tracked<T>(tracked: &Tracked<T>) -> Result<Self, core::OrmError> {
        let registration_id = tracked.relationship_registration_id().ok_or_else(|| {
            core::OrmError::compile(
                "relationship wrapper tracked mutation requires an entity attached to a DbContext",
            )
        })?;

        Ok(Self { registration_id })
    }

    pub const fn registration_id(&self) -> usize {
        self.registration_id
    }
}

/// Marker value for a single related entity navigation.
///
/// Navigation fields are not persisted as columns. They exist so
/// `#[derive(Entity)]` can attach navigation metadata to the entity while
/// future loading APIs decide explicitly when related rows are fetched.
#[derive(Clone)]
pub struct Navigation<T> {
    value: Option<T>,
    value_identity: Option<RelationshipTrackedIdentity>,
    relationship_changes: Vec<RelationshipNavigationChange<T>>,
    relationship_identity_changes: Vec<RelationshipNavigationIdentityChange>,
}

impl<T> Navigation<T> {
    /// Creates an empty navigation value.
    pub const fn empty() -> Self {
        Self {
            value: None,
            value_identity: None,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a navigation value containing a loaded related entity.
    pub fn loaded(value: T) -> Self {
        Self {
            value: Some(value),
            value_identity: None,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a navigation value from an optional related entity.
    pub fn from_option(value: Option<T>) -> Self {
        Self {
            value,
            value_identity: None,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Returns the loaded related entity when one has been attached.
    pub fn as_ref(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Replaces the loaded related entity.
    pub fn set(&mut self, value: Option<T>) {
        self.value = value;
        self.value_identity = None;
    }

    /// Explicitly replaces the related entity and records a relationship
    /// mutation for future graph persistence planning.
    ///
    /// Use `set(...)` for ORM materialization paths such as include loading;
    /// those paths populate memory state and must not be treated as user
    /// relationship changes.
    pub fn set_related(&mut self, value: Option<T>)
    where
        T: Clone,
    {
        let previous = self.value.clone();
        let previous_identity = self.value_identity;
        self.value = value.clone();
        self.value_identity = None;
        self.relationship_changes
            .push(RelationshipNavigationChange::Set {
                previous,
                current: value,
            });
        self.relationship_identity_changes
            .push(RelationshipNavigationIdentityChange::Set {
                previous: previous_identity,
                current: None,
            });
    }

    #[doc(hidden)]
    pub fn set_tracked_related(&mut self, value: Option<&Tracked<T>>) -> Result<(), core::OrmError>
    where
        T: Clone,
    {
        let previous = self.value.clone();
        let previous_identity = self.value_identity;
        let current_identity = value
            .map(RelationshipTrackedIdentity::from_tracked)
            .transpose()?;
        let current = value.map(|tracked| tracked.current().clone());

        self.value = current.clone();
        self.value_identity = current_identity;
        self.relationship_changes
            .push(RelationshipNavigationChange::Set { previous, current });
        self.relationship_identity_changes
            .push(RelationshipNavigationIdentityChange::Set {
                previous: previous_identity,
                current: current_identity,
            });

        Ok(())
    }

    /// Returns relationship mutations captured by explicit mutation APIs.
    pub fn relationship_changes(&self) -> &[RelationshipNavigationChange<T>] {
        &self.relationship_changes
    }

    #[doc(hidden)]
    pub fn relationship_identity_changes(&self) -> &[RelationshipNavigationIdentityChange] {
        &self.relationship_identity_changes
    }

    #[doc(hidden)]
    pub fn take_relationship_change_batch(
        &mut self,
    ) -> (
        Vec<RelationshipNavigationChange<T>>,
        Vec<RelationshipNavigationIdentityChange>,
    ) {
        (
            std::mem::take(&mut self.relationship_changes),
            std::mem::take(&mut self.relationship_identity_changes),
        )
    }

    /// Drains captured relationship mutations from this wrapper.
    pub fn take_relationship_changes(&mut self) -> Vec<RelationshipNavigationChange<T>> {
        self.take_relationship_change_batch().0
    }
}

impl<T> Default for Navigation<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Navigation<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Navigation")
            .field("value", &self.value)
            .finish()
    }
}

impl<T: PartialEq> PartialEq for Navigation<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Eq> Eq for Navigation<T> {}

/// Opt-in lazy single navigation wrapper.
///
/// This type never performs I/O by itself. It only records whether a related
/// value has been explicitly loaded by an ORM operation such as `include(...)`
/// or a future explicit lazy-loading API that receives a context-bearing value.
#[derive(Clone)]
pub struct LazyNavigation<T> {
    value: Option<T>,
    value_identity: Option<RelationshipTrackedIdentity>,
    loaded: bool,
    relationship_changes: Vec<RelationshipNavigationChange<T>>,
    relationship_identity_changes: Vec<RelationshipNavigationIdentityChange>,
}

impl<T> LazyNavigation<T> {
    /// Creates an unloaded lazy navigation.
    pub const fn unloaded() -> Self {
        Self {
            value: None,
            value_identity: None,
            loaded: false,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a loaded lazy navigation containing a related entity.
    pub fn loaded(value: T) -> Self {
        Self {
            value: Some(value),
            value_identity: None,
            loaded: true,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a loaded lazy navigation from an optional related entity.
    pub fn from_option(value: Option<T>) -> Self {
        Self {
            value,
            value_identity: None,
            loaded: true,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Returns whether a load operation has populated this wrapper.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Returns the loaded related entity when one is present.
    ///
    /// This is a memory-only accessor. It never executes SQL.
    pub fn as_ref(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Replaces the loaded value and marks this wrapper as loaded.
    pub fn set_loaded(&mut self, value: Option<T>) {
        self.value = value;
        self.value_identity = None;
        self.loaded = true;
    }

    /// Explicitly replaces the related entity, marks the wrapper loaded, and
    /// records a relationship mutation for future graph persistence planning.
    pub fn set_related(&mut self, value: Option<T>)
    where
        T: Clone,
    {
        let previous = self.value.clone();
        let previous_identity = self.value_identity;
        self.value = value.clone();
        self.value_identity = None;
        self.loaded = true;
        self.relationship_changes
            .push(RelationshipNavigationChange::Set {
                previous,
                current: value,
            });
        self.relationship_identity_changes
            .push(RelationshipNavigationIdentityChange::Set {
                previous: previous_identity,
                current: None,
            });
    }

    #[doc(hidden)]
    pub fn set_tracked_related(&mut self, value: Option<&Tracked<T>>) -> Result<(), core::OrmError>
    where
        T: Clone,
    {
        let previous = self.value.clone();
        let previous_identity = self.value_identity;
        let current_identity = value
            .map(RelationshipTrackedIdentity::from_tracked)
            .transpose()?;
        let current = value.map(|tracked| tracked.current().clone());

        self.value = current.clone();
        self.value_identity = current_identity;
        self.loaded = true;
        self.relationship_changes
            .push(RelationshipNavigationChange::Set { previous, current });
        self.relationship_identity_changes
            .push(RelationshipNavigationIdentityChange::Set {
                previous: previous_identity,
                current: current_identity,
            });

        Ok(())
    }

    /// Clears the cached value and marks this wrapper as unloaded.
    pub fn clear(&mut self) {
        self.value = None;
        self.value_identity = None;
        self.loaded = false;
    }

    /// Returns relationship mutations captured by explicit mutation APIs.
    pub fn relationship_changes(&self) -> &[RelationshipNavigationChange<T>] {
        &self.relationship_changes
    }

    #[doc(hidden)]
    pub fn relationship_identity_changes(&self) -> &[RelationshipNavigationIdentityChange] {
        &self.relationship_identity_changes
    }

    #[doc(hidden)]
    pub fn take_relationship_change_batch(
        &mut self,
    ) -> (
        Vec<RelationshipNavigationChange<T>>,
        Vec<RelationshipNavigationIdentityChange>,
    ) {
        (
            std::mem::take(&mut self.relationship_changes),
            std::mem::take(&mut self.relationship_identity_changes),
        )
    }

    /// Drains captured relationship mutations from this wrapper.
    pub fn take_relationship_changes(&mut self) -> Vec<RelationshipNavigationChange<T>> {
        self.take_relationship_change_batch().0
    }
}

impl<T> Default for LazyNavigation<T> {
    fn default() -> Self {
        Self::unloaded()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for LazyNavigation<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyNavigation")
            .field("value", &self.value)
            .field("loaded", &self.loaded)
            .finish()
    }
}

impl<T: PartialEq> PartialEq for LazyNavigation<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value && self.loaded == other.loaded
    }
}

impl<T: Eq> Eq for LazyNavigation<T> {}

/// Marker value for a collection navigation.
///
/// Collection navigation fields are ignored by column metadata and start empty
/// when an entity is materialized without an explicit include/load operation.
#[derive(Clone)]
pub struct Collection<T> {
    values: Vec<T>,
    value_identities: Vec<Option<RelationshipTrackedIdentity>>,
    relationship_changes: Vec<RelationshipCollectionChange<T>>,
    relationship_identity_changes: Vec<RelationshipCollectionIdentityChange>,
}

impl<T> Collection<T> {
    /// Creates an empty collection navigation.
    pub const fn empty() -> Self {
        Self {
            values: Vec::new(),
            value_identities: Vec::new(),
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a loaded collection navigation from existing values.
    pub fn from_vec(values: Vec<T>) -> Self {
        let value_identities = vec![None; values.len()];
        Self {
            values,
            value_identities,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Returns the loaded related entities.
    pub fn as_slice(&self) -> &[T] {
        &self.values
    }

    /// Explicitly appends a related value and records a relationship mutation
    /// for future graph persistence planning.
    pub fn push_related(&mut self, value: T)
    where
        T: Clone,
    {
        self.values.push(value.clone());
        self.value_identities.push(None);
        self.relationship_changes
            .push(RelationshipCollectionChange::Added(value));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Added(None));
    }

    #[doc(hidden)]
    pub fn push_tracked_related(&mut self, value: &Tracked<T>) -> Result<(), core::OrmError>
    where
        T: Clone,
    {
        let identity = RelationshipTrackedIdentity::from_tracked(value)?;
        let current = value.current().clone();

        self.values.push(current.clone());
        self.value_identities.push(Some(identity));
        self.relationship_changes
            .push(RelationshipCollectionChange::Added(current));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Added(Some(identity)));

        Ok(())
    }

    /// Explicitly removes a related value by index and records a relationship
    /// mutation for future graph persistence planning.
    pub fn remove_related_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        if index >= self.values.len() {
            return None;
        }
        let value = self.values.remove(index);
        let identity = self.value_identities.remove(index);
        self.relationship_changes
            .push(RelationshipCollectionChange::Removed(value.clone()));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Removed(identity));
        Some(value)
    }

    /// Returns relationship mutations captured by explicit mutation APIs.
    pub fn relationship_changes(&self) -> &[RelationshipCollectionChange<T>] {
        &self.relationship_changes
    }

    #[doc(hidden)]
    pub fn relationship_identity_changes(&self) -> &[RelationshipCollectionIdentityChange] {
        &self.relationship_identity_changes
    }

    #[doc(hidden)]
    pub fn take_relationship_change_batch(
        &mut self,
    ) -> (
        Vec<RelationshipCollectionChange<T>>,
        Vec<RelationshipCollectionIdentityChange>,
    ) {
        (
            std::mem::take(&mut self.relationship_changes),
            std::mem::take(&mut self.relationship_identity_changes),
        )
    }

    /// Drains captured relationship mutations from this wrapper.
    pub fn take_relationship_changes(&mut self) -> Vec<RelationshipCollectionChange<T>> {
        self.take_relationship_change_batch().0
    }
}

impl<T> Default for Collection<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Collection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collection")
            .field("values", &self.values)
            .finish()
    }
}

impl<T: PartialEq> PartialEq for Collection<T> {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
    }
}

impl<T: Eq> Eq for Collection<T> {}

/// Opt-in lazy collection navigation wrapper.
///
/// This type stores loaded values and load state, but it never owns a database
/// context and never performs I/O from accessors, formatting, cloning or
/// comparison. Loading must happen through an explicit ORM method.
#[derive(Clone)]
pub struct LazyCollection<T> {
    values: Vec<T>,
    value_identities: Vec<Option<RelationshipTrackedIdentity>>,
    loaded: bool,
    relationship_changes: Vec<RelationshipCollectionChange<T>>,
    relationship_identity_changes: Vec<RelationshipCollectionIdentityChange>,
}

impl<T> LazyCollection<T> {
    /// Creates an unloaded lazy collection.
    pub const fn unloaded() -> Self {
        Self {
            values: Vec::new(),
            value_identities: Vec::new(),
            loaded: false,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Creates a loaded lazy collection from existing values.
    pub fn from_vec(values: Vec<T>) -> Self {
        let value_identities = vec![None; values.len()];
        Self {
            values,
            value_identities,
            loaded: true,
            relationship_changes: Vec::new(),
            relationship_identity_changes: Vec::new(),
        }
    }

    /// Returns whether a load operation has populated this wrapper.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Returns loaded related entities.
    ///
    /// This is a memory-only accessor. It never executes SQL.
    pub fn as_slice(&self) -> &[T] {
        &self.values
    }

    /// Replaces the loaded values and marks this wrapper as loaded.
    pub fn set_loaded(&mut self, values: Vec<T>) {
        self.value_identities = vec![None; values.len()];
        self.values = values;
        self.loaded = true;
    }

    /// Explicitly appends a related value, marks this wrapper loaded, and
    /// records a relationship mutation for future graph persistence planning.
    pub fn push_related(&mut self, value: T)
    where
        T: Clone,
    {
        self.values.push(value.clone());
        self.value_identities.push(None);
        self.loaded = true;
        self.relationship_changes
            .push(RelationshipCollectionChange::Added(value));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Added(None));
    }

    #[doc(hidden)]
    pub fn push_tracked_related(&mut self, value: &Tracked<T>) -> Result<(), core::OrmError>
    where
        T: Clone,
    {
        let identity = RelationshipTrackedIdentity::from_tracked(value)?;
        let current = value.current().clone();

        self.values.push(current.clone());
        self.value_identities.push(Some(identity));
        self.loaded = true;
        self.relationship_changes
            .push(RelationshipCollectionChange::Added(current));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Added(Some(identity)));

        Ok(())
    }

    /// Explicitly removes a related value by index, marks this wrapper loaded,
    /// and records a relationship mutation for future graph persistence
    /// planning.
    pub fn remove_related_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        if index >= self.values.len() {
            return None;
        }
        let value = self.values.remove(index);
        let identity = self.value_identities.remove(index);
        self.loaded = true;
        self.relationship_changes
            .push(RelationshipCollectionChange::Removed(value.clone()));
        self.relationship_identity_changes
            .push(RelationshipCollectionIdentityChange::Removed(identity));
        Some(value)
    }

    /// Clears the cached values and marks this wrapper as unloaded.
    pub fn clear(&mut self) {
        self.values.clear();
        self.value_identities.clear();
        self.loaded = false;
    }

    /// Returns relationship mutations captured by explicit mutation APIs.
    pub fn relationship_changes(&self) -> &[RelationshipCollectionChange<T>] {
        &self.relationship_changes
    }

    #[doc(hidden)]
    pub fn relationship_identity_changes(&self) -> &[RelationshipCollectionIdentityChange] {
        &self.relationship_identity_changes
    }

    #[doc(hidden)]
    pub fn take_relationship_change_batch(
        &mut self,
    ) -> (
        Vec<RelationshipCollectionChange<T>>,
        Vec<RelationshipCollectionIdentityChange>,
    ) {
        (
            std::mem::take(&mut self.relationship_changes),
            std::mem::take(&mut self.relationship_identity_changes),
        )
    }

    /// Drains captured relationship mutations from this wrapper.
    pub fn take_relationship_changes(&mut self) -> Vec<RelationshipCollectionChange<T>> {
        self.take_relationship_change_batch().0
    }
}

impl<T> Default for LazyCollection<T> {
    fn default() -> Self {
        Self::unloaded()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for LazyCollection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyCollection")
            .field("values", &self.values)
            .field("loaded", &self.loaded)
            .finish()
    }
}

impl<T: PartialEq> PartialEq for LazyCollection<T> {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values && self.loaded == other.loaded
    }
}

impl<T: Eq> Eq for LazyCollection<T> {}

/// Builds a model snapshot from a context type that exposes entity metadata.
///
/// This is the helper used by consumer snapshot-export binaries.
pub fn model_snapshot_from_source<S: MigrationModelSource>() -> migrate::ModelSnapshot {
    migrate::ModelSnapshot::from_entities(S::entity_metadata())
}

/// Serializes the current model snapshot for a context as pretty JSON.
///
/// Consumer projects can print this from a small binary and pass it to the CLI
/// through `migration add --snapshot-bin`.
pub fn model_snapshot_json_from_source<S: MigrationModelSource>() -> Result<String, core::OrmError>
{
    model_snapshot_from_source::<S>().to_json_pretty()
}

pub mod prelude {
    pub use crate::AliasedEntityColumn;
    #[cfg(feature = "pool-bb8")]
    pub use crate::connect_shared_from_pool;
    #[cfg(feature = "static-sql")]
    pub use crate::sql;
    pub use crate::{
        ActiveRecord, ActiveTenant, AggregateProjections, AuditEntity, Collection, DbContext,
        DbContextEntitySet, DbSet, DbSetGroupedQuery, DbSetQuery, DbSetQueryIncludes,
        EntityColumnAliasExt, EntityColumnOrderExt, EntityColumnPredicateExt, EntityState,
        GroupByExpressions, IncludeCollection, IncludeNavigation, IncludePath, LazyCollection,
        LazyNavigation, MappedDbSet, MigrationModelSource, MssqlConnectionConfig,
        MssqlHealthCheckOptions, MssqlHealthCheckQuery, MssqlOperationalOptions,
        MssqlParameterLogMode, MssqlPoolBackend, MssqlPoolOptions, MssqlRetryOptions,
        MssqlSlowQueryOptions, MssqlTimeoutOptions, MssqlTracingOptions, Navigation, PageRequest,
        PredicateCompositionExt, QueryHint, QueryInspection, QueryTerminal, RawCommand, RawParam,
        RawParams, RawQuery, RawSqlExecution, RelationLoadExt, RelationshipCollectionChange,
        RelationshipNavigationChange, SelectProjections, SharedConnection, SoftDeleteContext,
        SoftDeleteEntity, SoftDeleteOperation, SoftDeleteProvider, SoftDeleteRequestValues,
        SoftDeleteValues, TenantContext, TenantScopedEntity, Tracked, model_snapshot_from_source,
        model_snapshot_json_from_source,
    };
    pub use crate::{
        AuditContext, AuditOperation, AuditProvider, AuditRequestValues, AuditValues,
        resolve_audit_values,
    };
    pub use crate::{
        ConvertedFieldPredicateExt, DerivedMapping, EntityBuilder, EntityConfiguration,
        EntityFields, EntityMapping, Field, FieldPredicateExt, MappedField, NullableFieldExt,
        NumericFieldExt, Relation, ScalarExprExt, Sql, SqlDefault, TextFieldExt, ToMany, ToOne,
        ValueConverter,
    };
    #[cfg(feature = "pool-bb8")]
    pub use crate::{MssqlPool, MssqlPoolBuilder, MssqlPooledConnection};
    pub use crate::{entity_mapping, query};
    pub use sql_orm_core::{
        Changeset, ColumnMetadata, ColumnValue, Entity, EntityColumn, EntityMetadata, EntityPolicy,
        EntityPolicyMetadata, ForeignKeyMetadata, FromRow, IdentityMetadata, IndexColumnMetadata,
        IndexMetadata, Insertable, NavigationKind, NavigationMetadata, OrmError,
        PrimaryKeyMetadata, ReferentialAction, Row, SqlServerType, SqlTypeMapping, SqlValue,
    };
    pub use sql_orm_macros::{
        AuditFields, Changeset, DbContext, Entity, FromRow, Insertable, SoftDeleteFields,
        TenantContext,
    };
    pub use sql_orm_query::{
        AggregateExpr, AggregateOrderBy, AggregatePredicate, AggregateProjection, Join, JoinType,
        QueryExecution, SelectProjection, SqlFunction,
    };
}

#[cfg(test)]
mod tests {
    use super::prelude::{
        ActiveRecord, ActiveTenant, AuditContext, AuditEntity, AuditFields, AuditOperation,
        AuditProvider, AuditRequestValues, AuditValues, Changeset, ColumnValue, DbContext,
        DbContextEntitySet, DbSet, Entity, EntityColumn, EntityColumnOrderExt,
        EntityColumnPredicateExt, EntityMetadata, EntityPolicy, EntityPolicyMetadata, EntityState,
        IdentityMetadata, Insertable, LazyCollection, LazyNavigation, MssqlConnectionConfig,
        MssqlOperationalOptions, MssqlPoolBackend, MssqlPoolOptions, MssqlRetryOptions,
        MssqlTimeoutOptions, NavigationKind, NavigationMetadata, OrmError, PageRequest,
        PredicateCompositionExt, PrimaryKeyMetadata, QueryExecution, QueryHint, RawCommand,
        RawParam, RawParams, RawQuery, RawSqlExecution, RelationshipCollectionChange,
        RelationshipNavigationChange, SelectProjection, SelectProjections, SharedConnection,
        SoftDeleteEntity, SoftDeleteFields, SqlServerType, SqlTypeMapping, SqlValue, TenantContext,
        TenantScopedEntity, Tracked,
    };
    use sql_orm_query::{Expr, OrderBy, Predicate, SortDirection, TableRef};
    use std::{sync::Arc, time::Duration};

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct PublicEntity;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct RelationshipTestEntity {
        id: i64,
    }

    static PUBLIC_ENTITY_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "PublicEntity",
        schema: "dbo",
        table: "public_entities",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &[],
        },
        indexes: &[],
        foreign_keys: &[],
        navigations: &[],
    };

    static RELATIONSHIP_TEST_ENTITY_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "RelationshipTestEntity",
        schema: "dbo",
        table: "relationship_test_entities",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &[],
        },
        indexes: &[],
        foreign_keys: &[],
        navigations: &[],
    };

    impl Entity for PublicEntity {
        fn metadata() -> &'static EntityMetadata {
            &PUBLIC_ENTITY_METADATA
        }
    }

    impl Entity for RelationshipTestEntity {
        fn metadata() -> &'static EntityMetadata {
            &RELATIONSHIP_TEST_ENTITY_METADATA
        }
    }

    fn relationship_entity(id: i64) -> RelationshipTestEntity {
        RelationshipTestEntity { id }
    }

    fn tracked_relationship_entity(
        registry: &Arc<super::TrackingRegistry>,
        id: i64,
    ) -> Tracked<RelationshipTestEntity> {
        let mut tracked = Tracked::from_added(relationship_entity(id));
        tracked.attach_registry(Arc::clone(registry));
        tracked
    }

    fn assert_navigation_identity_change(
        change: &super::RelationshipNavigationIdentityChange,
        expected_previous: Option<usize>,
        expected_current: Option<usize>,
    ) {
        match change {
            super::RelationshipNavigationIdentityChange::Set { previous, current } => {
                assert_eq!(
                    previous.as_ref().map(|identity| identity.registration_id()),
                    expected_previous
                );
                assert_eq!(
                    current.as_ref().map(|identity| identity.registration_id()),
                    expected_current
                );
            }
        }
    }

    fn assert_collection_identity_added(
        change: &super::RelationshipCollectionIdentityChange,
        expected: Option<usize>,
    ) {
        match change {
            super::RelationshipCollectionIdentityChange::Added(identity) => {
                assert_eq!(
                    identity.as_ref().map(|identity| identity.registration_id()),
                    expected
                );
            }
            other => panic!("expected added relationship identity change, got {other:?}"),
        }
    }

    fn assert_collection_identity_removed(
        change: &super::RelationshipCollectionIdentityChange,
        expected: Option<usize>,
    ) {
        match change {
            super::RelationshipCollectionIdentityChange::Removed(identity) => {
                assert_eq!(
                    identity.as_ref().map(|identity| identity.registration_id()),
                    expected
                );
            }
            other => panic!("expected removed relationship identity change, got {other:?}"),
        }
    }

    struct PublicPolicy;

    impl EntityPolicy for PublicPolicy {
        const POLICY_NAME: &'static str = "public_policy";
        const COLUMN_NAMES: &'static [&'static str] = &[];

        fn columns() -> &'static [super::core::ColumnMetadata] {
            &[]
        }
    }

    #[allow(dead_code)]
    #[derive(SoftDeleteFields)]
    struct PublicSoftDelete {
        #[orm(sql_type = "datetime2")]
        deleted_at: Option<String>,

        #[orm(nullable)]
        #[orm(length = 120)]
        deleted_by: Option<String>,
    }

    #[allow(dead_code)]
    #[derive(AuditFields)]
    struct PublicAudit {
        #[orm(created_at)]
        #[orm(unsafe_default_sql = "SYSUTCDATETIME()")]
        #[orm(sql_type = "datetime2")]
        #[orm(updatable = false)]
        created_at: String,

        #[orm(created_by)]
        #[orm(column = "created_by_user_id")]
        created_by: Option<i64>,

        #[orm(updated_by)]
        #[orm(nullable)]
        #[orm(length = 120)]
        updated_by: Option<String>,
    }

    #[allow(dead_code)]
    #[derive(TenantContext)]
    struct PublicTenant {
        #[orm(column = "company_id")]
        tenant_id: i64,
    }

    #[test]
    fn exposes_public_prelude() {
        let error = OrmError::new("public-api");
        let raw_query_type = core::any::type_name::<RawQuery<PublicEntity>>();
        let raw_command_type = core::any::type_name::<RawCommand>();
        let projection_type = core::any::type_name::<SelectProjection>();
        let query_hint = QueryHint::Recompile;
        let raw_execution = RawSqlExecution::ReadOnly;
        let query_execution = QueryExecution::ReadOnly;
        fn assert_raw_param<T: RawParam>() {}
        fn assert_raw_params<T: RawParams>() {}
        fn assert_select_projections<T: SelectProjections>() {}

        assert!(raw_query_type.contains("RawQuery"));
        assert!(raw_command_type.contains("RawCommand"));
        assert!(projection_type.contains("SelectProjection"));
        assert_raw_param::<i64>();
        assert_raw_param::<SqlValue>();
        assert_raw_params::<(bool, i64)>();
        assert_select_projections::<(EntityColumn<PublicEntity>,)>();
        assert_eq!(query_hint, QueryHint::Recompile);
        assert_eq!(raw_execution, RawSqlExecution::ReadOnly);
        assert_eq!(query_execution, QueryExecution::ReadOnly);
        assert_eq!(error.message(), "public-api");
        assert_eq!(
            ColumnValue::new("email", SqlValue::String("ana@example.com".to_string())),
            ColumnValue {
                column_name: "email",
                value: SqlValue::String("ana@example.com".to_string()),
            }
        );
        assert_eq!(String::SQL_SERVER_TYPE, SqlServerType::NVarChar);
        assert_eq!(PageRequest::new(2, 25).page, 2);
    }

    #[test]
    fn exposes_entity_contract_in_prelude() {
        assert_eq!(PublicEntity::metadata().table, "public_entities");
    }

    #[test]
    fn exposes_navigation_metadata_contract_in_prelude() {
        let navigation = NavigationMetadata::new(
            "owner",
            NavigationKind::BelongsTo,
            "User",
            "auth",
            "users",
            &["owner_id"],
            &["id"],
            Some("fk_posts_owner_id_users"),
        );

        assert_eq!(navigation.rust_field, "owner");
        assert_eq!(navigation.kind, NavigationKind::BelongsTo);
        assert!(navigation.targets_table("auth", "users"));
        assert!(navigation.uses_foreign_key("fk_posts_owner_id_users"));
    }

    #[test]
    fn lazy_navigation_wrappers_are_memory_only_state_containers() {
        let mut owner = LazyNavigation::unloaded();
        assert!(!owner.is_loaded());
        assert_eq!(owner.as_ref(), None);

        owner.set_loaded(Some(7_i64));
        assert!(owner.is_loaded());
        assert_eq!(owner.as_ref(), Some(&7_i64));

        let cloned = owner.clone();
        assert_eq!(
            format!("{:?}", cloned),
            "LazyNavigation { value: Some(7), loaded: true }"
        );

        owner.clear();
        assert!(!owner.is_loaded());
        assert_eq!(owner.as_ref(), None);

        let mut children = LazyCollection::unloaded();
        assert!(!children.is_loaded());
        assert!(children.as_slice().is_empty());

        children.set_loaded(vec![1_i64, 2_i64]);
        assert!(children.is_loaded());
        assert_eq!(children.as_slice(), &[1_i64, 2_i64]);

        let cloned = children.clone();
        assert_eq!(
            format!("{:?}", cloned),
            "LazyCollection { values: [1, 2], loaded: true }"
        );

        children.clear();
        assert!(!children.is_loaded());
        assert!(children.as_slice().is_empty());
    }

    #[test]
    fn navigation_wrappers_capture_only_explicit_relationship_mutations() {
        let mut owner = super::Navigation::loaded(1_i64);
        assert!(owner.relationship_changes().is_empty());

        owner.set(Some(2_i64));
        assert_eq!(owner.as_ref(), Some(&2_i64));
        assert!(
            owner.relationship_changes().is_empty(),
            "include/materialization setter must not capture relationship commands"
        );

        owner.set_related(Some(3_i64));
        assert_eq!(owner.as_ref(), Some(&3_i64));
        assert_eq!(
            owner.relationship_changes(),
            &[RelationshipNavigationChange::Set {
                previous: Some(2_i64),
                current: Some(3_i64),
            }]
        );
        assert_eq!(
            owner.take_relationship_changes(),
            vec![RelationshipNavigationChange::Set {
                previous: Some(2_i64),
                current: Some(3_i64),
            }]
        );
        assert!(owner.relationship_changes().is_empty());

        let mut lazy_owner = LazyNavigation::unloaded();
        lazy_owner.set_loaded(Some(10_i64));
        assert!(lazy_owner.relationship_changes().is_empty());

        lazy_owner.set_related(None);
        assert!(lazy_owner.is_loaded());
        assert_eq!(
            lazy_owner.relationship_changes(),
            &[RelationshipNavigationChange::Set {
                previous: Some(10_i64),
                current: None,
            }]
        );
        assert_eq!(
            format!("{:?}", lazy_owner),
            "LazyNavigation { value: None, loaded: true }"
        );
    }

    #[test]
    fn collection_wrappers_capture_only_explicit_relationship_mutations() {
        let mut children = super::Collection::from_vec(vec![1_i64, 2_i64]);
        assert!(children.relationship_changes().is_empty());

        children.push_related(3_i64);
        assert_eq!(children.as_slice(), &[1_i64, 2_i64, 3_i64]);
        assert_eq!(
            children.relationship_changes(),
            &[RelationshipCollectionChange::Added(3_i64)]
        );

        assert_eq!(children.remove_related_at(0), Some(1_i64));
        assert_eq!(children.as_slice(), &[2_i64, 3_i64]);
        assert_eq!(
            children.take_relationship_changes(),
            vec![
                RelationshipCollectionChange::Added(3_i64),
                RelationshipCollectionChange::Removed(1_i64),
            ]
        );
        assert!(children.relationship_changes().is_empty());
        assert_eq!(children.remove_related_at(10), None);
        assert!(children.relationship_changes().is_empty());

        let mut lazy_children = LazyCollection::unloaded();
        lazy_children.set_loaded(vec![7_i64]);
        assert!(lazy_children.is_loaded());
        assert!(lazy_children.relationship_changes().is_empty());

        lazy_children.push_related(8_i64);
        assert_eq!(lazy_children.remove_related_at(0), Some(7_i64));
        assert_eq!(lazy_children.as_slice(), &[8_i64]);
        assert_eq!(
            lazy_children.relationship_changes(),
            &[
                RelationshipCollectionChange::Added(8_i64),
                RelationshipCollectionChange::Removed(7_i64),
            ]
        );
        assert_eq!(
            format!("{:?}", lazy_children),
            "LazyCollection { values: [8], loaded: true }"
        );
    }

    #[test]
    fn navigation_wrappers_capture_tracked_relationship_identities() {
        let registry = Arc::new(super::TrackingRegistry::default());
        let tracked_one = tracked_relationship_entity(&registry, 1);
        let tracked_two = tracked_relationship_entity(&registry, 2);
        let tracked_one_id = tracked_one.relationship_registration_id().unwrap();
        let tracked_two_id = tracked_two.relationship_registration_id().unwrap();

        let mut owner = super::Navigation::empty();
        owner.set_tracked_related(Some(&tracked_one)).unwrap();
        owner.set_tracked_related(Some(&tracked_two)).unwrap();
        owner.set_tracked_related(None).unwrap();

        assert_eq!(owner.as_ref(), None);
        let (changes, identity_changes) = owner.take_relationship_change_batch();
        assert_eq!(
            changes,
            vec![
                RelationshipNavigationChange::Set {
                    previous: None,
                    current: Some(relationship_entity(1)),
                },
                RelationshipNavigationChange::Set {
                    previous: Some(relationship_entity(1)),
                    current: Some(relationship_entity(2)),
                },
                RelationshipNavigationChange::Set {
                    previous: Some(relationship_entity(2)),
                    current: None,
                },
            ]
        );
        assert_eq!(identity_changes.len(), 3);
        assert_navigation_identity_change(&identity_changes[0], None, Some(tracked_one_id));
        assert_navigation_identity_change(
            &identity_changes[1],
            Some(tracked_one_id),
            Some(tracked_two_id),
        );
        assert_navigation_identity_change(&identity_changes[2], Some(tracked_two_id), None);
        assert!(owner.relationship_changes().is_empty());
        assert!(owner.relationship_identity_changes().is_empty());

        let mut lazy_owner = LazyNavigation::unloaded();
        lazy_owner.set_loaded(Some(relationship_entity(10)));
        lazy_owner.set_tracked_related(Some(&tracked_one)).unwrap();

        assert!(lazy_owner.is_loaded());
        assert_eq!(lazy_owner.as_ref(), Some(&relationship_entity(1)));
        let (changes, identity_changes) = lazy_owner.take_relationship_change_batch();
        assert_eq!(
            changes,
            vec![RelationshipNavigationChange::Set {
                previous: Some(relationship_entity(10)),
                current: Some(relationship_entity(1)),
            }]
        );
        assert_eq!(identity_changes.len(), 1);
        assert_navigation_identity_change(&identity_changes[0], None, Some(tracked_one_id));
        assert!(lazy_owner.relationship_identity_changes().is_empty());
    }

    #[test]
    fn collection_wrappers_capture_tracked_relationship_identities() {
        let registry = Arc::new(super::TrackingRegistry::default());
        let tracked = tracked_relationship_entity(&registry, 1);
        let tracked_id = tracked.relationship_registration_id().unwrap();

        let mut children = super::Collection::from_vec(vec![relationship_entity(10)]);
        children.push_related(relationship_entity(20));
        children.push_tracked_related(&tracked).unwrap();

        assert_eq!(
            children.as_slice(),
            &[
                relationship_entity(10),
                relationship_entity(20),
                relationship_entity(1),
            ]
        );
        assert_eq!(children.remove_related_at(0), Some(relationship_entity(10)));
        assert_eq!(children.remove_related_at(1), Some(relationship_entity(1)));

        let (changes, identity_changes) = children.take_relationship_change_batch();
        assert_eq!(
            changes,
            vec![
                RelationshipCollectionChange::Added(relationship_entity(20)),
                RelationshipCollectionChange::Added(relationship_entity(1)),
                RelationshipCollectionChange::Removed(relationship_entity(10)),
                RelationshipCollectionChange::Removed(relationship_entity(1)),
            ]
        );
        assert_eq!(identity_changes.len(), 4);
        assert_collection_identity_added(&identity_changes[0], None);
        assert_collection_identity_added(&identity_changes[1], Some(tracked_id));
        assert_collection_identity_removed(&identity_changes[2], None);
        assert_collection_identity_removed(&identity_changes[3], Some(tracked_id));
        assert!(children.relationship_changes().is_empty());
        assert!(children.relationship_identity_changes().is_empty());

        let mut lazy_children = LazyCollection::unloaded();
        lazy_children.set_loaded(vec![relationship_entity(30)]);
        lazy_children.push_tracked_related(&tracked).unwrap();

        assert!(lazy_children.is_loaded());
        assert_eq!(
            lazy_children.as_slice(),
            &[relationship_entity(30), relationship_entity(1)]
        );
        assert_eq!(
            lazy_children.remove_related_at(1),
            Some(relationship_entity(1))
        );

        let (changes, identity_changes) = lazy_children.take_relationship_change_batch();
        assert_eq!(
            changes,
            vec![
                RelationshipCollectionChange::Added(relationship_entity(1)),
                RelationshipCollectionChange::Removed(relationship_entity(1)),
            ]
        );
        assert_eq!(identity_changes.len(), 2);
        assert_collection_identity_added(&identity_changes[0], Some(tracked_id));
        assert_collection_identity_removed(&identity_changes[1], Some(tracked_id));
        assert!(lazy_children.relationship_identity_changes().is_empty());
    }

    #[test]
    fn tracked_relationship_mutations_reject_detached_entities() {
        let detached = Tracked::from_added(relationship_entity(1));

        let mut owner = super::Navigation::empty();
        let error = owner.set_tracked_related(Some(&detached)).unwrap_err();
        assert_eq!(error.kind(), super::core::OrmErrorKind::Compile);
        assert_eq!(
            error.message(),
            "relationship wrapper tracked mutation requires an entity attached to a DbContext"
        );
        assert!(owner.relationship_changes().is_empty());
        assert!(owner.relationship_identity_changes().is_empty());

        let mut children = super::Collection::empty();
        let error = children.push_tracked_related(&detached).unwrap_err();
        assert_eq!(error.kind(), super::core::OrmErrorKind::Compile);
        assert_eq!(
            error.message(),
            "relationship wrapper tracked mutation requires an entity attached to a DbContext"
        );
        assert!(children.relationship_changes().is_empty());
        assert!(children.relationship_identity_changes().is_empty());

        let mut lazy_children = LazyCollection::unloaded();
        let error = lazy_children.push_tracked_related(&detached).unwrap_err();
        assert_eq!(error.kind(), super::core::OrmErrorKind::Compile);
        assert!(lazy_children.relationship_changes().is_empty());
        assert!(lazy_children.relationship_identity_changes().is_empty());
    }

    #[test]
    fn exposes_entity_policy_contract_in_prelude() {
        assert_eq!(
            PublicPolicy::metadata(),
            EntityPolicyMetadata::new("public_policy", &[])
        );
    }

    #[test]
    fn exposes_audit_entity_contract_in_prelude() {
        struct PublicAuditEntity;

        impl Entity for PublicAuditEntity {
            fn metadata() -> &'static EntityMetadata {
                &PUBLIC_ENTITY_METADATA
            }
        }

        impl AuditEntity for PublicAuditEntity {
            fn audit_policy() -> Option<EntityPolicyMetadata> {
                Some(EntityPolicyMetadata::new("audit", &[]))
            }
        }

        assert_eq!(
            PublicAuditEntity::audit_policy(),
            Some(EntityPolicyMetadata::new("audit", &[]))
        );
    }

    #[test]
    fn exposes_soft_delete_contract_in_prelude() {
        struct PublicSoftDeleteEntity;

        impl Entity for PublicSoftDeleteEntity {
            fn metadata() -> &'static EntityMetadata {
                &PUBLIC_ENTITY_METADATA
            }
        }

        impl SoftDeleteEntity for PublicSoftDeleteEntity {
            fn soft_delete_policy() -> Option<EntityPolicyMetadata> {
                Some(EntityPolicyMetadata::new("soft_delete", &[]))
            }
        }

        assert_eq!(
            PublicSoftDeleteEntity::soft_delete_policy(),
            Some(EntityPolicyMetadata::new("soft_delete", &[]))
        );
    }

    #[test]
    fn exposes_tenant_contract_in_prelude() {
        struct PublicTenantEntity;

        impl Entity for PublicTenantEntity {
            fn metadata() -> &'static EntityMetadata {
                &PUBLIC_ENTITY_METADATA
            }
        }

        impl TenantScopedEntity for PublicTenantEntity {
            fn tenant_policy() -> Option<EntityPolicyMetadata> {
                Some(EntityPolicyMetadata::new("tenant", &[]))
            }
        }

        assert_eq!(
            PublicTenantEntity::tenant_policy(),
            Some(EntityPolicyMetadata::new("tenant", &[]))
        );
    }

    #[test]
    fn exposes_audit_runtime_contract_in_prelude() {
        struct PublicAuditProvider;

        impl AuditProvider for PublicAuditProvider {
            fn values(&self, context: AuditContext<'_>) -> Result<Vec<ColumnValue>, OrmError> {
                assert_eq!(context.operation, AuditOperation::Update);
                assert!(context.request_values.is_some());

                Ok(vec![ColumnValue::new(
                    "updated_at",
                    SqlValue::String("provider-updated-at".to_string()),
                )])
            }
        }

        let request_values = AuditRequestValues::new(vec![ColumnValue::new(
            "updated_by",
            SqlValue::String("request-updated-by".to_string()),
        )]);
        let context = AuditContext {
            entity: PublicEntity::metadata(),
            operation: AuditOperation::Update,
            request_values: Some(&request_values),
        };

        let provider = PublicAuditProvider;
        let values = provider.values(context).unwrap();

        assert_eq!(request_values.values()[0].column_name, "updated_by");
        assert_eq!(values[0].column_name, "updated_at");
    }

    #[test]
    fn derives_audit_fields_policy_metadata_from_public_prelude() {
        let metadata = PublicAudit::metadata();

        assert_eq!(metadata.name, "audit");
        assert_eq!(metadata.columns.len(), 3);
        assert_eq!(metadata.columns[0].rust_field, "created_at");
        assert_eq!(metadata.columns[0].column_name, "created_at");
        assert_eq!(metadata.columns[0].sql_type, SqlServerType::DateTime2);
        assert_eq!(metadata.columns[0].default_sql, Some("SYSUTCDATETIME()"));
        assert!(metadata.columns[0].insertable);
        assert!(!metadata.columns[0].updatable);
        assert_eq!(metadata.columns[1].column_name, "created_by_user_id");
        assert!(metadata.columns[1].nullable);
        assert_eq!(metadata.columns[1].sql_type, SqlServerType::BigInt);
        assert_eq!(metadata.columns[2].max_length, Some(120));
        assert!(metadata.columns[2].updatable);
        assert_eq!(
            <PublicAudit as EntityPolicy>::COLUMN_NAMES,
            &["created_at", "created_by_user_id", "updated_by"]
        );

        let audit_values = PublicAudit {
            created_at: "2026-04-28T00:00:00Z".to_string(),
            created_by: Some(7),
            updated_by: None,
        }
        .audit_values();

        assert_eq!(
            audit_values,
            vec![
                ColumnValue::new(
                    "created_at",
                    SqlValue::String("2026-04-28T00:00:00Z".to_string())
                ),
                ColumnValue::new("created_by_user_id", SqlValue::I64(7)),
                ColumnValue::new("updated_by", SqlValue::TypedNull(SqlServerType::NVarChar)),
            ]
        );
    }

    #[test]
    fn derives_tenant_context_policy_metadata_from_public_prelude() {
        let metadata = PublicTenant::metadata();
        let tenant = PublicTenant { tenant_id: 42 };
        let active_tenant = ActiveTenant::from_context(&tenant);

        assert_eq!(metadata.name, "tenant");
        assert_eq!(metadata.columns.len(), 1);
        assert_eq!(metadata.columns[0].rust_field, "tenant_id");
        assert_eq!(metadata.columns[0].column_name, "company_id");
        assert_eq!(metadata.columns[0].sql_type, SqlServerType::BigInt);
        assert!(metadata.columns[0].insertable);
        assert!(!metadata.columns[0].updatable);
        assert_eq!(
            <PublicTenant as EntityPolicy>::COLUMN_NAMES,
            &["company_id"]
        );
        assert_eq!(PublicTenant::COLUMN_NAME, "company_id");
        assert_eq!(tenant.tenant_value(), SqlValue::I64(42));
        assert_eq!(active_tenant.column_name, "company_id");
        assert_eq!(active_tenant.value, SqlValue::I64(42));
    }

    #[test]
    fn exposes_operational_configuration_surface() {
        let options = MssqlOperationalOptions::new()
            .with_timeouts(MssqlTimeoutOptions::new().with_query_timeout(Duration::from_secs(30)))
            .with_retry(MssqlRetryOptions::enabled(
                2,
                Duration::from_millis(50),
                Duration::from_secs(1),
            ))
            .with_pool(MssqlPoolOptions::bb8(12));
        let config = MssqlConnectionConfig::from_connection_string_with_options(
            "server=tcp:localhost,1433;database=master;user=sa;password=Password123;TrustServerCertificate=true",
            options,
        )
        .unwrap();

        assert_eq!(config.options().pool.backend, MssqlPoolBackend::Bb8);
        assert_eq!(config.options().pool.max_size, 12);
    }

    #[cfg(feature = "pool-bb8")]
    #[test]
    fn exposes_pool_surface_when_feature_is_enabled() {
        let builder = super::MssqlPool::builder().max_size(8);

        assert_eq!(builder.options().max_size, 8);
    }

    #[cfg(feature = "pool-bb8")]
    #[test]
    fn exposes_dbcontext_pool_wiring_when_feature_is_enabled() {
        let _from_pool = DerivedDbContext::from_pool;
        let _shared_from_pool = super::connect_shared_from_pool;
    }

    #[test]
    fn exposes_dbcontext_entity_set_contract_in_prelude() {
        fn require_trait<C, E>()
        where
            C: DbContextEntitySet<E>,
            E: Entity,
        {
        }

        require_trait::<DerivedDbContext, DerivedUser>();
    }

    #[test]
    fn exposes_dbcontext_health_check_contract_in_prelude() {
        let _health_check = DerivedDbContext::health_check;
        let _trait_health_check = <DerivedDbContext as DbContext>::health_check;
    }

    #[test]
    fn exposes_dbcontext_soft_delete_runtime_helpers() {
        let _with_soft_delete_provider = DerivedDbContext::with_soft_delete_provider;
        let _with_soft_delete_request_values = DerivedDbContext::with_soft_delete_request_values;
        let _with_soft_delete_values = DerivedDbContext::with_soft_delete_values::<SoftDelete>;
        let _clear_soft_delete_request_values = DerivedDbContext::clear_soft_delete_request_values;
        let _shared_with_soft_delete_values =
            SharedConnection::with_soft_delete_values::<SoftDelete>;
    }

    #[test]
    fn exposes_dbcontext_audit_runtime_helpers() {
        let _with_audit_provider = DerivedDbContext::with_audit_provider;
        let _with_audit_request_values = DerivedDbContext::with_audit_request_values;
        let _clear_audit_request_values = DerivedDbContext::clear_audit_request_values;
        let _shared_with_audit_provider = SharedConnection::with_audit_provider;
        let _shared_with_audit_request_values = SharedConnection::with_audit_request_values;
        let _shared_clear_audit_request_values = SharedConnection::clear_audit_request_values;
    }

    #[test]
    fn exposes_dbcontext_tenant_runtime_helpers() {
        let _with_tenant = DerivedDbContext::with_tenant::<PublicTenant>;
        let _clear_tenant = DerivedDbContext::clear_tenant;
        let _shared_with_tenant = SharedConnection::with_tenant::<PublicTenant>;
        let _shared_clear_tenant = SharedConnection::clear_tenant;
    }

    #[test]
    fn exposes_migration_model_source_contract_in_prelude() {
        fn require_trait<C: super::MigrationModelSource>() {}

        require_trait::<DerivedDbContext>();
        assert_eq!(
            <DerivedDbContext as super::MigrationModelSource>::entity_metadata()
                .iter()
                .map(|metadata| metadata.table)
                .collect::<Vec<_>>(),
            vec!["users", "audit_entries"]
        );
    }

    #[test]
    fn exposes_model_snapshot_export_helpers() {
        let snapshot = super::model_snapshot_from_source::<DerivedDbContext>();
        let json = super::model_snapshot_json_from_source::<DerivedDbContext>().unwrap();

        assert_eq!(
            snapshot
                .schemas
                .iter()
                .flat_map(|schema| schema.tables.iter().map(|table| table.name.as_str()))
                .collect::<Vec<_>>(),
            vec!["users", "audit_entries"]
        );
        assert!(json.contains("\"name\": \"auth\""));
        assert!(json.contains("\"name\": \"users\""));
    }

    #[test]
    fn exposes_active_record_contract_in_prelude() {
        fn require_trait<E: ActiveRecord>() {}

        require_trait::<PublicEntity>();
    }

    #[test]
    fn exposes_tracking_surface_in_prelude() {
        let tracked = Tracked::from_loaded(String::from("tracked"));

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(tracked.current(), "tracked");
    }

    #[allow(dead_code)]
    #[derive(Entity, Debug, Clone)]
    #[orm(table = "users", schema = "auth")]
    #[orm(index(name = "ix_users_email_created_by", columns(email, created_by)))]
    struct DerivedUser {
        #[orm(primary_key)]
        #[orm(identity)]
        id: i64,

        #[orm(length = 180)]
        #[orm(unique)]
        email: String,

        #[orm(nullable)]
        #[orm(index(name = "ix_users_display_name"))]
        display_name: Option<String>,

        #[orm(unsafe_default_sql = "'system'")]
        created_by: String,

        #[orm(rowversion)]
        version: Vec<u8>,
    }

    #[tokio::test]
    async fn qry006_entity_terminals_require_original_columns_including_nullable_fields() {
        let users = DbSet::<DerivedUser>::disconnected();
        let required = || {
            [
                DerivedUser::id,
                DerivedUser::email,
                DerivedUser::created_by,
                DerivedUser::version,
            ]
        };
        let error = users.query().select(required()).all().await.unwrap_err();
        assert_eq!(error.kind(), super::core::OrmErrorKind::Compile);
        assert!(error.message().contains("display_name"));

        let error = users
            .query()
            .select(DerivedUser::id)
            .first()
            .await
            .unwrap_err();
        assert!(error.message().contains("email"));
        assert!(error.message().contains("all_as or first_as"));

        for replacement in [
            SelectProjection::expr_as(Expr::from(DerivedUser::display_name), "nickname"),
            SelectProjection::expr_as(Expr::from(DerivedUser::email), "display_name"),
            SelectProjection::expr_as(Expr::Value(SqlValue::Null), "display_name"),
        ] {
            let mut columns = required().into_select_projections();
            columns.push(replacement);
            let error = users.query().select(columns).first().await.unwrap_err();
            assert!(
                error
                    .message()
                    .contains("requires root column `display_name`")
            );
        }
    }

    #[tokio::test]
    async fn qry006_complete_entity_and_partial_dto_reach_the_connection() {
        #[derive(Debug, super::macros::FromRow)]
        struct IdOnly {
            #[allow(dead_code)]
            id: i64,
        }

        let users = DbSet::<DerivedUser>::disconnected();
        let complete = (
            DerivedUser::version,
            DerivedUser::created_by,
            DerivedUser::email,
            DerivedUser::display_name,
            DerivedUser::id,
        );
        for error in [
            users
                .query()
                .select(complete.clone())
                .all()
                .await
                .unwrap_err(),
            users.query().select(complete).first().await.unwrap_err(),
            users
                .query()
                .select(DerivedUser::id)
                .all_as::<IdOnly>()
                .await
                .unwrap_err(),
            users
                .query()
                .select(DerivedUser::id)
                .first_as::<IdOnly>()
                .await
                .unwrap_err(),
        ] {
            assert!(
                error
                    .message()
                    .contains("requires an initialized shared connection")
            );
        }
    }

    #[allow(dead_code)]
    #[derive(Entity, Debug, Clone)]
    struct AuditEntry {
        id: i64,
        payload: String,
    }

    #[allow(dead_code)]
    #[derive(SoftDeleteFields)]
    struct SoftDelete {
        #[orm(deleted_at)]
        deleted_at: Option<String>,
    }

    #[derive(Insertable, Debug, Clone)]
    #[orm(entity = DerivedUser)]
    struct NewDerivedUser {
        email: String,
        display_name: Option<String>,
        #[orm(column = "created_by")]
        author: String,
    }

    #[derive(Changeset, Debug, Clone)]
    #[orm(entity = DerivedUser)]
    struct UpdateDerivedUser {
        email: Option<String>,
        display_name: Option<Option<String>>,
        #[orm(column = "created_by")]
        author: Option<String>,
    }

    #[allow(dead_code)]
    #[derive(DbContext, Debug, Clone)]
    struct DerivedDbContext {
        pub users: DbSet<DerivedUser>,
        pub audit_entries: DbSet<AuditEntry>,
    }

    #[test]
    fn derives_entity_metadata_from_struct_attributes() {
        let metadata = DerivedUser::metadata();

        assert_eq!(metadata.rust_name, "DerivedUser");
        assert_eq!(metadata.schema, "auth");
        assert_eq!(metadata.table, "users");
        assert_eq!(metadata.primary_key.columns, &["id"]);
        assert_eq!(metadata.indexes.len(), 3);

        let id = metadata.field("id").expect("id column metadata");
        assert_eq!(id.sql_type, SqlServerType::BigInt);
        assert_eq!(id.identity, Some(IdentityMetadata::new(1, 1)));
        assert!(!id.insertable);
        assert!(!id.updatable);

        let email = metadata.field("email").expect("email column metadata");
        assert_eq!(email.sql_type, SqlServerType::NVarChar);
        assert_eq!(email.max_length, Some(180));
        assert!(!email.nullable);

        let display_name = metadata
            .field("display_name")
            .expect("display_name column metadata");
        assert!(display_name.nullable);
        assert_eq!(display_name.max_length, Some(255));

        let created_by = metadata
            .field("created_by")
            .expect("created_by column metadata");
        assert_eq!(created_by.default_sql, Some("'system'"));

        let version = metadata.field("version").expect("version column metadata");
        assert_eq!(version.sql_type, SqlServerType::RowVersion);
        assert!(version.rowversion);
        assert!(!version.insertable);
        assert!(!version.updatable);

        assert_eq!(metadata.indexes[0].name, "ux_users_email");
        assert!(metadata.indexes[0].unique);
        assert_eq!(metadata.indexes[1].name, "ix_users_display_name");
        assert!(!metadata.indexes[1].unique);
        assert_eq!(metadata.indexes[2].name, "ix_users_email_created_by");
        assert_eq!(metadata.indexes[2].columns.len(), 2);
        assert_eq!(metadata.indexes[2].columns[0].column_name, "email");
        assert_eq!(metadata.indexes[2].columns[1].column_name, "created_by");
        assert!(!metadata.indexes[2].columns[0].descending);
        assert!(!metadata.indexes[2].columns[1].descending);
    }

    #[test]
    fn derives_default_table_and_primary_key_convention() {
        let metadata = AuditEntry::metadata();

        assert_eq!(metadata.schema, "dbo");
        assert_eq!(metadata.table, "audit_entries");
        assert_eq!(metadata.primary_key.columns, &["id"]);

        let payload = metadata.field("payload").expect("payload column metadata");
        assert_eq!(payload.sql_type, SqlServerType::NVarChar);
        assert_eq!(payload.max_length, Some(255));
        assert!(payload.insertable);
        assert!(payload.updatable);
    }

    #[test]
    fn exposes_static_columns_for_future_query_builder() {
        let email: EntityColumn<DerivedUser> = DerivedUser::email;
        let version = DerivedUser::version;
        let payload = AuditEntry::payload;

        assert_eq!(email.rust_field(), "email");
        assert_eq!(email.column_name(), "email");
        assert_eq!(email.entity_metadata().table, "users");
        assert_eq!(email.metadata().max_length, Some(180));

        assert_eq!(version.column_name(), "version");
        assert_eq!(version.metadata().sql_type, SqlServerType::RowVersion);
        assert!(!version.metadata().insertable);

        assert_eq!(payload.entity_metadata().table, "audit_entries");
        assert_eq!(payload.metadata().column_name, "payload");
    }

    #[test]
    fn exposes_public_column_predicate_extensions() {
        assert_eq!(
            DerivedUser::email.eq("ana@example.com".to_string()),
            Predicate::eq(
                Expr::from(DerivedUser::email),
                Expr::value(SqlValue::String("ana@example.com".to_string()))
            )
        );
        assert_eq!(
            DerivedUser::display_name.is_null(),
            Predicate::is_null(Expr::from(DerivedUser::display_name))
        );
        assert_eq!(
            DerivedUser::email.contains("@example.com"),
            Predicate::like_escaped(
                Expr::from(DerivedUser::email),
                Expr::value(SqlValue::String("%@example.com%".to_string())),
                '\\'
            )
        );
        assert_eq!(
            DerivedUser::email.asc(),
            OrderBy::new(TableRef::new("auth", "users"), "email", SortDirection::Asc)
        );
        assert_eq!(
            DerivedUser::email
                .contains("@example.com")
                .and(DerivedUser::display_name.is_not_null()),
            Predicate::and(vec![
                Predicate::like_escaped(
                    Expr::from(DerivedUser::email),
                    Expr::value(SqlValue::String("%@example.com%".to_string())),
                    '\\'
                ),
                Predicate::is_not_null(Expr::from(DerivedUser::display_name))
            ])
        );
    }

    #[test]
    fn derives_insertable_values_from_named_fields() {
        let insertable = NewDerivedUser {
            email: "ana@example.com".to_string(),
            display_name: None,
            author: "system".to_string(),
        };

        let values = <NewDerivedUser as Insertable<DerivedUser>>::values(&insertable);

        assert_eq!(
            values,
            vec![
                ColumnValue::new("email", SqlValue::String("ana@example.com".to_string())),
                ColumnValue::new("display_name", SqlValue::TypedNull(SqlServerType::NVarChar)),
                ColumnValue::new("created_by", SqlValue::String("system".to_string())),
            ]
        );
    }

    #[test]
    fn derives_changeset_with_outer_option_semantics() {
        let changeset = UpdateDerivedUser {
            email: Some("ana.maria@example.com".to_string()),
            display_name: Some(None),
            author: None,
        };

        let changes = <UpdateDerivedUser as Changeset<DerivedUser>>::changes(&changeset);

        assert_eq!(
            changes,
            vec![
                ColumnValue::new(
                    "email",
                    SqlValue::String("ana.maria@example.com".to_string())
                ),
                ColumnValue::new("display_name", SqlValue::TypedNull(SqlServerType::NVarChar)),
            ]
        );
    }
}
