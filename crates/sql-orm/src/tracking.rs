//! Stable explicit change tracking surface.
//!
//! Stage 21 promoted `Tracked<T>` and `save_changes()` to stable for explicit
//! tracking of entities with simple primary keys. The stabilized contract has
//! validated identity registration, registry-owned pending snapshots after
//! wrapper drop, explicit state APIs, no-op change detection, operation
//! ordering, transaction behavior for direct connections, policy integration,
//! runtime SQL Server coverage and public compile-time coverage.
//!
//! Wrapper lifetime is not required for pending `Added`, `Modified` and
//! `Deleted` entries: registry-owned snapshots keep that work available after
//! wrapper drop or consume.
//!
//! This module intentionally defines only the minimal public contracts for the
//! future tracking pipeline. In this stage it does not:
//! - replace the explicit `DbSet`/`ActiveRecord` APIs
//! - infer inserts, updates or deletes globally outside of `Tracked<T>`
//! - keep dropped unchanged wrappers in the unit of work
//!
//! Stable entry points:
//! - `DbSet::find_tracked(id)` for existing entities with single-column PK
//! - `DbSet::add_tracked(entity)` for new entities pending insertion
//! - `DbSet::remove_tracked(&mut tracked)` for explicit tracked deletion
//! - `Tracked::mark_modified()`, `Tracked::mark_deleted()`,
//!   `Tracked::mark_unchanged()` and `Tracked::detach()` for explicit state
//!   transitions on a wrapper
//! - `DbContext::save_changes()` for explicit persistence of registry entries
//!
//! Observable limits in the current stage:
//! - dropped `Added`, `Modified` and `Deleted` wrappers still participate in
//!   `save_changes()` through registry-owned snapshots
//! - mutable access marks `Unchanged` entities as `Modified` immediately
//! - loaded entities are registered with a deterministic identity made from
//!   entity type, schema, table and the complete ordered primary key
//! - reloading a detached loaded identity reattaches to the registry-owned
//!   snapshot; loading the same identity while another wrapper is still
//!   attached returns `OrmError` instead of keeping silent duplicates. This is
//!   the first stable-cut public policy: one live `Tracked<T>` handle per
//!   persisted identity per context.
//! - added entities use temporary local identities until a successful insert
//!   returns their persisted primary key
//! - explicit detach removes an entry from the registry without touching the
//!   database
//! - clearing the tracker removes every current registry entry
//! - dropping an unchanged wrapper is still equivalent to detach in this
//!   stable explicit-tracking cut
//! - removing a tracked `Added` entity cancels the pending insert locally
//! - successful tracked deletes unregister the wrapper from the internal registry
//! - rowversion conflicts are still surfaced as `OrmError::ConcurrencyConflict`
//! - `find_tracked_by_key` loads named composite keys for `save_changes()`
//! - `tracked.save(&db).await` and `tracked.delete(&db).await` have explicit
//!   wrapper semantics, so they do not dereference to Active Record and leave
//!   stale tracker state behind
//! - navigation includes and explicit navigation loads attach values to the
//!   root entity only; related entities are not automatically registered in the
//!   tracker and relationship changes are not persisted as graph
//!   updates
//! - future relationship persistence is intentionally deferred until graph
//!   update semantics can define dependent insert/delete behavior, foreign-key
//!   updates, direct many-to-many exclusions and conflict handling without
//!   bypassing the existing `DbSet` persistence paths

use crate::EntityPersist;
use crate::{
    RelationshipCollectionIdentityChange, RelationshipMutationBatch,
    RelationshipMutationIdentityChange, RelationshipNavigationIdentityChange,
};
use core::ops::{Deref, DerefMut};
use sql_orm_core::{ColumnValue, Entity, EntityMetadata, NavigationKind, OrmError};
use std::any::{Any, TypeId};
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

/// Lifecycle state for a tracked entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityState {
    /// Entity was loaded and has not requested mutable access.
    Unchanged,
    /// Entity was added locally and should be inserted by `save_changes()`.
    Added,
    /// Entity was loaded and then mutably accessed.
    Modified,
    /// Entity was explicitly marked for deletion.
    Deleted,
}

/// Snapshot-based wrapper for explicitly tracked entities.
///
/// `Tracked<T>` keeps the original snapshot together with the current value so
/// later stages can compare and persist changes without relying on runtime
/// proxies or reflection. Registry-owned snapshots keep pending `Added`,
/// `Modified` and `Deleted` work alive after a wrapper is dropped or consumed.
/// Cloning a wrapper copies its visible state and snapshots, but the clone is
/// detached from the registry.
/// Calling [`Tracked::detach`] repeatedly is a no-op after the first detach and
/// does not reset the visible wrapper state.
///
/// State can be inspected with [`Tracked::state`] and changed explicitly with
/// [`Tracked::mark_modified`], [`Tracked::mark_deleted`],
/// [`Tracked::mark_unchanged`] and [`Tracked::detach`]. Immediate
/// persistence through [`Tracked::save`] and [`Tracked::delete`] delegates to
/// the same `DbSet`/Active Record pipelines used by ordinary CRUD.
pub struct Tracked<T> {
    inner: Box<TrackedInner<T>>,
    registration_id: Option<usize>,
    tracking_registry: Option<TrackingRegistryHandle>,
}

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedEntityRegistration {
    pub entry_id: usize,
    pub entity_rust_name: &'static str,
    pub state: EntityState,
}

#[doc(hidden)]
#[derive(Debug, Default)]
pub struct TrackingRegistry {
    state: Mutex<TrackingRegistryState>,
}

#[doc(hidden)]
pub type TrackingRegistryHandle = Arc<TrackingRegistry>;

#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveChangesOperationPlan {
    added_order: Vec<usize>,
    modified_order: Vec<usize>,
    deleted_order: Vec<usize>,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct RelationshipCommand {
    kind: RelationshipCommandKind,
    relationship_values: Vec<ColumnValue>,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct RelationshipCommandBatchContext {
    root: RelationshipCommandBatchRoot,
    clear_relationship_values: Vec<ColumnValue>,
    required: bool,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum RelationshipCommandBatchRoot {
    Principal {
        registration_id: usize,
        set_relationship_values: Vec<ColumnValue>,
    },
    Dependent {
        registration_id: usize,
        principal_relationship_values: Vec<RelationshipPrincipalValues>,
    },
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct RelationshipPrincipalValues {
    principal_registration_id: usize,
    relationship_values: Vec<ColumnValue>,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationshipCommandKind {
    AttachNew {
        principal_registration_id: usize,
        dependent_registration_id: usize,
    },
    Move {
        from_principal_registration_id: Option<usize>,
        to_principal_registration_id: usize,
        dependent_registration_id: usize,
    },
    Remove {
        principal_registration_id: usize,
        dependent_registration_id: usize,
        required: bool,
    },
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RelationshipReconciliationPlan {
    operations: Vec<ReconciledRelationshipOperation>,
    // A new principal can share its placeholder key with other new principals.
    // Bind by tracking identity until INSERT returns the actual key.
    principals: std::collections::HashMap<usize, std::collections::BTreeMap<&'static str, usize>>,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub struct ReconciledRelationshipOperation {
    registration_id: usize,
    kind: ReconciledRelationshipOperationKind,
    relationship_values: Vec<ColumnValue>,
}

#[doc(hidden)]
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconciledRelationshipOperationKind {
    Insert,
    Update,
    Delete,
}

#[allow(dead_code)]
impl RelationshipCommandBatchContext {
    pub(crate) fn for_principal(
        principal_registration_id: usize,
        set_relationship_values: Vec<ColumnValue>,
        clear_relationship_values: Vec<ColumnValue>,
        required: bool,
    ) -> Self {
        Self {
            root: RelationshipCommandBatchRoot::Principal {
                registration_id: principal_registration_id,
                set_relationship_values,
            },
            clear_relationship_values,
            required,
        }
    }

    pub(crate) fn for_dependent(
        dependent_registration_id: usize,
        principal_relationship_values: Vec<RelationshipPrincipalValues>,
        clear_relationship_values: Vec<ColumnValue>,
        required: bool,
    ) -> Self {
        Self {
            root: RelationshipCommandBatchRoot::Dependent {
                registration_id: dependent_registration_id,
                principal_relationship_values,
            },
            clear_relationship_values,
            required,
        }
    }
}

#[allow(dead_code)]
impl RelationshipPrincipalValues {
    pub(crate) fn new(
        principal_registration_id: usize,
        relationship_values: Vec<ColumnValue>,
    ) -> Self {
        Self {
            principal_registration_id,
            relationship_values,
        }
    }
}

#[allow(dead_code)]
impl RelationshipCommand {
    pub(crate) fn attach_new_dependent(
        principal_registration_id: usize,
        dependent_registration_id: usize,
        relationship_values: Vec<ColumnValue>,
    ) -> Self {
        Self {
            kind: RelationshipCommandKind::AttachNew {
                principal_registration_id,
                dependent_registration_id,
            },
            relationship_values,
        }
    }

    pub(crate) fn move_dependent(
        from_principal_registration_id: Option<usize>,
        to_principal_registration_id: usize,
        dependent_registration_id: usize,
        relationship_values: Vec<ColumnValue>,
    ) -> Self {
        Self {
            kind: RelationshipCommandKind::Move {
                from_principal_registration_id,
                to_principal_registration_id,
                dependent_registration_id,
            },
            relationship_values,
        }
    }

    pub(crate) fn remove_dependent(
        principal_registration_id: usize,
        dependent_registration_id: usize,
        required: bool,
        relationship_values: Vec<ColumnValue>,
    ) -> Self {
        Self {
            kind: RelationshipCommandKind::Remove {
                principal_registration_id,
                dependent_registration_id,
                required,
            },
            relationship_values,
        }
    }
}

#[doc(hidden)]
#[allow(dead_code)]
pub(crate) fn relationship_commands_from_batch(
    batch: &RelationshipMutationBatch,
    context: &RelationshipCommandBatchContext,
) -> Result<Vec<RelationshipCommand>, OrmError> {
    let navigation = batch.navigation();
    if navigation.kind == NavigationKind::ManyToMany {
        return Err(relationship_conflict_error(
            "direct many-to-many relationship mutations are not supported by tracking",
        ));
    }

    if navigation.local_columns.len() != 1 || navigation.target_columns.len() != 1 {
        return Err(relationship_conflict_error(
            "relationship command collection currently supports only simple foreign keys",
        ));
    }

    let mut commands = Vec::new();
    for change in batch.changes() {
        match change {
            RelationshipMutationIdentityChange::Collection(
                RelationshipCollectionIdentityChange::Added(identity),
            ) => {
                let (principal_registration_id, set_relationship_values) =
                    principal_relationship_values(context)?;
                let dependent_registration_id =
                    required_relationship_identity(identity.as_ref(), "collection add")?;
                commands.push(RelationshipCommand::attach_new_dependent(
                    principal_registration_id,
                    dependent_registration_id,
                    set_relationship_values,
                ));
            }
            RelationshipMutationIdentityChange::Collection(
                RelationshipCollectionIdentityChange::Removed(identity),
            ) => {
                let principal_registration_id = principal_registration_id(context)?;
                let dependent_registration_id =
                    required_relationship_identity(identity.as_ref(), "collection remove")?;
                commands.push(RelationshipCommand::remove_dependent(
                    principal_registration_id,
                    dependent_registration_id,
                    context.required,
                    context.clear_relationship_values.clone(),
                ));
            }
            RelationshipMutationIdentityChange::Navigation(
                RelationshipNavigationIdentityChange::Set { previous, current },
            ) => append_navigation_set_commands(&mut commands, context, previous, current)?,
        }
    }

    Ok(commands)
}

#[allow(dead_code)]
impl RelationshipReconciliationPlan {
    pub(crate) fn operations(&self) -> &[ReconciledRelationshipOperation] {
        &self.operations
    }

    #[doc(hidden)]
    pub fn finish_inserts(&mut self) {
        self.operations
            .retain(|op| op.kind != ReconciledRelationshipOperationKind::Insert);
    }

    pub(crate) fn pending_principals(&self, dependent: usize) -> impl Iterator<Item = &usize> {
        self.principals
            .get(&dependent)
            .into_iter()
            .flat_map(|columns| columns.values())
    }

    fn bind_new_principal(
        &mut self,
        dependent: usize,
        principal: usize,
        values: &[ColumnValue],
    ) -> Result<(), OrmError> {
        let columns = self.principals.entry(dependent).or_default();
        for value in values {
            if columns
                .insert(value.column_name, principal)
                .is_some_and(|other| other != principal)
            {
                return Err(relationship_conflict_error(
                    "different new principals assigned to the same dependent foreign key",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn bind_values(
        &self,
        registry: &TrackingRegistry,
        operation: &ReconciledRelationshipOperation,
        mut values: Vec<ColumnValue>,
    ) -> Result<Vec<ColumnValue>, OrmError> {
        let mut resolved = operation.relationship_values().to_vec();
        let state = registry.state.lock().unwrap();
        for assignment in &mut resolved {
            let Some(&principal) = self
                .principals
                .get(&operation.registration_id)
                .and_then(|columns| columns.get(assignment.column_name))
            else {
                continue;
            };
            let index = state.entry_index_or_error(principal)?;
            let TrackedPrimaryKeyIdentity::Persisted(crate::PersistedKey(
                crate::active_record::KeyParts::Simple(key),
            )) = &state.entries[index].identity.primary_key
            else {
                return Err(relationship_conflict_error(
                    "principal key is unavailable before dependent write",
                ));
            };
            if let Some(field) = values
                .iter_mut()
                .find(|field| field.column_name == assignment.column_name)
            {
                if field.value == assignment.value || field.value.is_null() {
                    field.value = key.clone();
                }
            }
            assignment.value = key.clone();
        }
        crate::context::merge_relationship_values(values, &resolved)
    }

    #[cfg(test)]
    pub(crate) fn from_operations_for_test(
        operations: Vec<ReconciledRelationshipOperation>,
    ) -> Self {
        Self {
            operations,
            ..Self::default()
        }
    }

    fn push_or_merge(
        &mut self,
        operation: ReconciledRelationshipOperation,
    ) -> Result<(), OrmError> {
        let Some(existing) = self
            .operations
            .iter_mut()
            .find(|existing| existing.registration_id == operation.registration_id)
        else {
            self.operations.push(operation);
            return Ok(());
        };

        if existing.kind != operation.kind {
            return Err(relationship_conflict_error(
                "relationship commands produced conflicting entity operations for one tracked entity",
            ));
        }

        for value in operation.relationship_values {
            if let Some(existing_value) = existing
                .relationship_values
                .iter()
                .find(|existing| existing.column_name == value.column_name)
            {
                if existing_value.value != value.value {
                    return Err(relationship_conflict_error(format!(
                        "relationship commands assign different values to column `{}` for one tracked entity",
                        value.column_name
                    )));
                }
                continue;
            }
            existing.relationship_values.push(value);
        }

        Ok(())
    }
}

#[allow(dead_code)]
impl ReconciledRelationshipOperation {
    #[cfg(test)]
    pub(crate) fn for_test(
        registration_id: usize,
        kind: ReconciledRelationshipOperationKind,
        relationship_values: Vec<ColumnValue>,
    ) -> Self {
        Self {
            registration_id,
            kind,
            relationship_values,
        }
    }

    pub(crate) fn registration_id(&self) -> usize {
        self.registration_id
    }

    pub(crate) fn kind(&self) -> ReconciledRelationshipOperationKind {
        self.kind
    }

    pub(crate) fn relationship_values(&self) -> &[ColumnValue] {
        &self.relationship_values
    }
}

struct TrackedInner<T> {
    original: T,
    current: T,
    state: EntityState,
}

#[derive(Debug, Default)]
struct TrackingRegistryState {
    next_registration_id: usize,
    next_temporary_identity: u64,
    entries: Vec<TrackingRegistration>,
}

struct TrackingRegistration {
    loaded_paths: crate::LoadedPaths,
    registration_id: usize,
    identity: TrackedIdentity,
    entity_type_id: TypeId,
    entity_rust_name: &'static str,
    inner_address: usize,
    wrapper_attached: bool,
    transaction_writes: usize,
    release_on_commit: bool,
    state: EntityState,
    snapshots: Box<dyn Any + Send + Sync>,
    sync_current_from_wrapper: unsafe fn(&mut Box<dyn Any + Send + Sync>, usize),
    set_wrapper_state: unsafe fn(usize, EntityState),
}

impl fmt::Debug for TrackingRegistration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackingRegistration")
            .field("registration_id", &self.registration_id)
            .field("identity", &self.identity)
            .field("entity_type_id", &self.entity_type_id)
            .field("entity_rust_name", &self.entity_rust_name)
            .field("inner_address", &self.inner_address)
            .field("wrapper_attached", &self.wrapper_attached)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq)]
struct TrackedIdentity {
    entity_type_id: TypeId,
    entity_rust_name: &'static str,
    schema: &'static str,
    table: &'static str,
    primary_key: TrackedPrimaryKeyIdentity,
}

#[derive(Debug, Clone, PartialEq)]
enum TrackedPrimaryKeyIdentity {
    Persisted(crate::PersistedKey),
    Temporary(u64),
}

#[derive(Clone)]
#[allow(dead_code)]
struct TrackingSnapshots<E> {
    original: E,
    current: E,
}

#[derive(Clone)]
pub(crate) struct RegisteredTracked<E> {
    registration_id: usize,
    inner_address: usize,
    tracking_registry: TrackingRegistryHandle,
    _entity: PhantomData<fn() -> E>,
}

impl<T: Clone> Tracked<T> {
    /// Creates a tracked value loaded from persistence.
    pub fn from_loaded(entity: T) -> Self {
        Self {
            inner: Box::new(TrackedInner {
                original: entity.clone(),
                current: entity,
                state: EntityState::Unchanged,
            }),
            registration_id: None,
            tracking_registry: None,
        }
    }

    /// Creates a tracked value that represents a new entity pending insertion.
    pub fn from_added(entity: T) -> Self {
        Self {
            inner: Box::new(TrackedInner {
                original: entity.clone(),
                current: entity,
                state: EntityState::Added,
            }),
            registration_id: None,
            tracking_registry: None,
        }
    }
}

impl<T> Tracked<T> {
    /// Returns the original snapshot captured when tracking started.
    pub fn original(&self) -> &T {
        &self.inner.original
    }

    /// Returns the current in-memory value.
    pub fn current(&self) -> &T {
        &self.inner.current
    }

    /// Returns the current tracking state.
    pub const fn state(&self) -> EntityState {
        self.inner.state
    }

    /// Explicitly marks this tracked value as `Modified`.
    ///
    /// `Added` values remain `Added` because they still need an insert, and
    /// `Deleted` values remain `Deleted` because deletion wins over pending
    /// modifications until the caller explicitly marks the value unchanged.
    pub fn mark_modified(&mut self) {
        self.mark_modified_if_unchanged();
    }

    /// Explicitly marks this tracked value as `Deleted`.
    ///
    /// This is a state transition only; it does not execute SQL. Calling it
    /// for an `Added` wrapper cancels the pending local insert by detaching the
    /// wrapper from the tracker.
    pub fn mark_deleted(&mut self) {
        let was_added = self.inner.state == EntityState::Added;
        self.set_state(EntityState::Deleted);
        if was_added {
            self.detach_registry();
        }
    }

    /// Explicitly accepts the current in-memory value as unchanged.
    ///
    /// The current value becomes the new original snapshot and later
    /// `save_changes()` calls ignore this wrapper until it is marked or
    /// mutably accessed again.
    pub fn mark_unchanged(&mut self)
    where
        T: Clone + Send + Sync + 'static,
    {
        self.inner.original = self.inner.current.clone();
        if let (Some(registration_id), Some(registry)) =
            (self.registration_id, self.tracking_registry.as_ref())
        {
            registry.set_snapshots(
                registration_id,
                self.inner.original.clone(),
                self.inner.current.clone(),
            );
        }
        self.set_state(EntityState::Unchanged);
    }

    /// Detaches this wrapper from its context tracker without executing SQL.
    ///
    /// Detach removes the registration from the current context unit of work
    /// and leaves the visible wrapper state unchanged.
    pub fn detach(&mut self) {
        self.detach_registry();
    }

    #[doc(hidden)]
    pub fn relationship_registration_id(&self) -> Option<usize> {
        self.registration_id
    }

    /// Returns mutable access to the current value and marks the entity as
    /// modified when it was previously loaded as unchanged.
    pub fn current_mut(&mut self) -> &mut T {
        self.mark_modified_if_unchanged();
        &mut self.inner.current
    }

    pub(crate) fn current_mut_without_state_change(&mut self) -> &mut T {
        &mut self.inner.current
    }

    fn mark_modified_if_unchanged(&mut self) {
        if self.inner.state == EntityState::Unchanged {
            self.set_state(EntityState::Modified);
        }
    }

    fn set_state(&mut self, state: EntityState) {
        self.inner.state = state;
        if let (Some(registration_id), Some(registry)) =
            (self.registration_id, self.tracking_registry.as_ref())
        {
            registry.set_state(registration_id, state);
        }
    }

    pub(crate) fn detach_registry(&mut self) {
        if let (Some(registration_id), Some(registry)) =
            (self.registration_id.take(), self.tracking_registry.take())
        {
            registry.unregister(registration_id);
        }
    }

    /// Persists this tracked entity immediately through the Active Record
    /// pipeline and synchronizes the tracking snapshot after success.
    ///
    /// This method exists so `tracked.save(&db).await` has explicit tracking
    /// semantics instead of dereferencing to `T::save(&db)` and leaving the
    /// tracker with a stale original snapshot. `Unchanged` wrappers are a
    /// no-op, `Added` and `Modified` wrappers use the same persistence path as
    /// Active Record, and `Deleted` wrappers return an error.
    #[allow(clippy::manual_async_fn)]
    pub fn save<C>(
        &mut self,
        db: &C,
    ) -> impl core::future::Future<Output = Result<(), OrmError>> + Send
    where
        C: crate::DbContextEntitySet<T> + Sync,
        T: crate::ActiveRecord
            + crate::AuditEntity
            + crate::EntityPersist
            + crate::EntityPrimaryKey
            + crate::SoftDeleteEntity
            + crate::TenantScopedEntity
            + Clone
            + sql_orm_core::FromRow
            + Send,
    {
        async move {
            match self.inner.state {
                EntityState::Unchanged => Ok(()),
                EntityState::Deleted => Err(OrmError::compile(
                    "tracked deleted entities cannot be saved; detach them or persist deletion",
                )),
                EntityState::Added | EntityState::Modified => {
                    let set = db.db_set();
                    let composite = T::metadata().primary_key.columns.len() > 1;
                    let persisted = if composite && self.inner.state == EntityState::Modified {
                        let key = unchanged_key(&self.inner.original, &self.inner.current)?;
                        set.update_matching(
                            set.key_predicate(key)?,
                            self.inner.current.update_changes(),
                            self.inner.original.concurrency_token()?,
                        )
                        .await?
                        .ok_or_else(|| {
                            OrmError::concurrency(
                                "tracked save could not update the original primary key",
                            )
                        })?
                    } else if composite {
                        set.insert_entity(&self.inner.current).await?
                    } else {
                        let mut value = self.inner.current.clone();
                        crate::ActiveRecord::save(&mut value, db).await?;
                        value
                    };
                    if let (Some(registration_id), Some(registry)) =
                        (self.registration_id, self.tracking_registry.as_ref())
                    {
                        let key = <T as crate::EntityPrimaryKey>::persisted_key(&persisted)?;
                        registry.update_persisted_identity::<T>(registration_id, key)?;
                        registry.set_snapshots(
                            registration_id,
                            persisted.clone(),
                            persisted.clone(),
                        );
                    }
                    self.inner.current = persisted.clone();
                    self.inner.original = persisted;
                    self.set_state(EntityState::Unchanged);

                    Ok(())
                }
            }
        }
    }

    /// Deletes this tracked entity immediately through the Active Record
    /// pipeline and removes it from the context tracker after success.
    ///
    /// Calling `tracked.delete(&db).await` on an `Added` wrapper cancels the
    /// local insert without touching the database. Persisted wrappers delegate
    /// to Active Record delete and detach after the row is affected, so a later
    /// `save_changes()` will not issue a second delete for the same wrapper.
    #[allow(clippy::manual_async_fn)]
    pub fn delete<C>(
        &mut self,
        db: &C,
    ) -> impl core::future::Future<Output = Result<bool, OrmError>> + Send
    where
        C: crate::DbContextEntitySet<T> + Sync,
        T: crate::ActiveRecord
            + crate::EntityPersist
            + crate::EntityPrimaryKey
            + crate::SoftDeleteEntity
            + crate::TenantScopedEntity
            + Clone
            + sql_orm_core::FromRow
            + Send,
    {
        async move {
            match self.inner.state {
                EntityState::Added => {
                    self.set_state(EntityState::Deleted);
                    self.detach_registry();
                    Ok(false)
                }
                EntityState::Deleted => Ok(false),
                EntityState::Unchanged | EntityState::Modified => {
                    unchanged_key(&self.inner.original, &self.inner.current)?;
                    let deleted = crate::ActiveRecord::delete(&self.inner.original, db).await?;
                    if deleted {
                        self.set_state(EntityState::Deleted);
                        self.detach_registry();
                    }
                    Ok(deleted)
                }
            }
        }
    }
}

impl<T: Clone> Tracked<T> {
    /// Consumes the tracked wrapper and returns the current entity value.
    pub fn into_current(self) -> T {
        self.current().clone()
    }
}

impl<T: Entity + Clone> Tracked<T> {
    pub(crate) fn attach_registry_loaded(
        &mut self,
        registry: TrackingRegistryHandle,
        key: impl Into<crate::PersistedKey>,
    ) -> Result<(), OrmError> {
        self.attach_registry_with_paths(registry, key, Default::default())
    }

    fn attach_registry_with_paths(
        &mut self,
        registry: TrackingRegistryHandle,
        key: impl Into<crate::PersistedKey>,
        paths: crate::LoadedPaths,
    ) -> Result<(), OrmError> {
        let registration_id = registry.register_or_attach_loaded(self, key, paths)?;
        self.registration_id = Some(registration_id);
        self.tracking_registry = Some(registry);
        Ok(())
    }

    pub(crate) fn attach_registry_added(&mut self, registry: TrackingRegistryHandle) {
        let registration_id = registry.register_added(self);
        self.registration_id = Some(registration_id);
        self.tracking_registry = Some(registry);
    }

    #[cfg(test)]
    pub(crate) fn attach_registry(&mut self, registry: TrackingRegistryHandle) {
        self.attach_registry_added(registry);
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.current()
    }
}

impl<T> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.current_mut()
    }
}

impl TrackingRegistry {
    pub(crate) fn attach_query_result<E: Entity + Clone + crate::EntityPrimaryKey>(
        self: &Arc<Self>,
        value: E,
        paths: crate::LoadedPaths,
    ) -> Result<Tracked<E>, OrmError> {
        let key = value.persisted_key()?;
        let mut tracked = Tracked::from_loaded(value);
        tracked.attach_registry_with_paths(self.clone(), key, paths)?;
        Ok(tracked)
    }

    pub(crate) fn set_loaded_paths(&self, id: usize, paths: crate::LoadedPaths) {
        let mut state = self.state.lock().unwrap();
        if let Some(i) = state.entry_index(id) {
            state.entries[i].loaded_paths = paths;
        }
    }

    pub(crate) fn loaded_paths(&self, id: usize) -> crate::LoadedPaths {
        let state = self.state.lock().unwrap();
        state
            .entry_index(id)
            .map(|i| state.entries[i].loaded_paths.clone())
            .unwrap_or_default()
    }

    pub(crate) fn registered_key<E: Entity>(
        self: &Arc<Self>,
        key: crate::PersistedKey,
    ) -> Option<RegisteredTracked<E>> {
        let identity = TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Persisted(key));
        let state = self.state.lock().unwrap();
        let entry = state
            .entries
            .iter()
            .find(|entry| entry.identity == identity)?;
        Some(RegisteredTracked {
            registration_id: entry.registration_id,
            inner_address: entry.inner_address,
            tracking_registry: self.clone(),
            _entity: PhantomData,
        })
    }

    pub(crate) fn register_or_attach_loaded<E: Entity + Clone>(
        &self,
        tracked: &mut Tracked<E>,
        key: impl Into<crate::PersistedKey>,
        paths: crate::LoadedPaths,
    ) -> Result<usize, OrmError> {
        let key = key.into();
        let identity =
            TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Persisted(key.clone()));
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");

        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.identity == identity)
        {
            if entry.wrapper_attached {
                return Err(duplicate_live_identity_error::<E>(&key));
            }

            if !paths.is_empty() {
                return Err(OrmError::compile(
                    "cannot replace a pending tracked snapshot with another include query",
                ));
            }

            let Some(snapshots) = entry.snapshots.downcast_ref::<TrackingSnapshots<E>>() else {
                return Err(OrmError::mapping(format!(
                    "tracked entity `{}` has incompatible registry snapshots",
                    E::metadata().rust_name,
                )));
            };

            tracked.inner.original = snapshots.original.clone();
            tracked.inner.current = snapshots.current.clone();
            tracked.inner.state = entry.state;
            entry.inner_address = tracked.inner.as_ref() as *const TrackedInner<E> as usize;
            entry.wrapper_attached = true;
            entry.release_on_commit = false;
            return Ok(entry.registration_id);
        }

        let id = state.push_registration(tracked, identity);
        state
            .entries
            .last_mut()
            .expect("new registration")
            .loaded_paths = paths;
        Ok(id)
    }

    pub(crate) fn register_added<E: Entity + Clone>(&self, tracked: &Tracked<E>) -> usize {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        let temporary_identity = state.next_temporary_identity;
        state.next_temporary_identity += 1;
        let identity = TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Temporary(
            temporary_identity,
        ));
        state.push_registration(tracked, identity)
    }

    fn drop_unchanged_wrapper(&self, id: usize) {
        let mut state = self.state.lock().unwrap();
        let Some(index) = state.entry_index(id) else {
            return;
        };
        let entry = &mut state.entries[index];
        if entry.transaction_writes == 0 {
            state.entries.remove(index);
        } else {
            // A rollback can still turn this accepted write into pending work.
            entry.wrapper_attached = false;
            entry.inner_address = 0;
            entry.release_on_commit = true;
        }
    }

    pub(crate) fn unregister(&self, registration_id: usize) {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        state
            .entries
            .retain(|entry| entry.registration_id != registration_id);
    }

    pub(crate) fn set_state(&self, registration_id: usize, tracked_state: EntityState) {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        if let Some(entry_index) = state.entry_index(registration_id) {
            state.set_entry_state(entry_index, tracked_state);
        }
    }

    pub(crate) fn detach_wrapper(&self, registration_id: usize) {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.registration_id == registration_id)
        {
            if entry.wrapper_attached {
                unsafe {
                    (entry.sync_current_from_wrapper)(&mut entry.snapshots, entry.inner_address);
                }
            }
            entry.wrapper_attached = false;
            entry.inner_address = 0;
        }
    }

    pub(crate) fn set_snapshots<E: Clone + Send + Sync + 'static>(
        &self,
        registration_id: usize,
        original: E,
        current: E,
    ) {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.registration_id == registration_id)
        {
            entry.snapshots = Box::new(TrackingSnapshots::<E> { original, current });
        }
    }

    fn sync_current_snapshot_from_wrapper(&self, registration_id: usize) {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        if let Some(entry) = state
            .entries
            .iter_mut()
            .find(|entry| entry.registration_id == registration_id)
            .filter(|entry| entry.wrapper_attached)
        {
            unsafe {
                (entry.sync_current_from_wrapper)(&mut entry.snapshots, entry.inner_address);
            }
        }
    }

    fn is_wrapper_attached(&self, registration_id: usize) -> bool {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .find(|entry| entry.registration_id == registration_id)
            .is_some_and(|entry| entry.wrapper_attached)
    }

    fn state_of(&self, registration_id: usize) -> Option<EntityState> {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .find(|entry| entry.registration_id == registration_id)
            .map(|entry| entry.state)
    }

    #[allow(dead_code)]
    fn original_snapshot_of<E: Clone + Send + Sync + 'static>(
        &self,
        registration_id: usize,
    ) -> Option<E> {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .find(|entry| entry.registration_id == registration_id)
            .and_then(|entry| entry.snapshots.downcast_ref::<TrackingSnapshots<E>>())
            .map(|snapshots| snapshots.original.clone())
    }

    #[allow(dead_code)]
    pub(crate) fn current_snapshot_of<E: Clone + Send + Sync + 'static>(
        &self,
        registration_id: usize,
    ) -> Option<E> {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .find(|entry| entry.registration_id == registration_id)
            .and_then(|entry| entry.snapshots.downcast_ref::<TrackingSnapshots<E>>())
            .map(|snapshots| snapshots.current.clone())
    }

    fn snapshot_pair_of<E: Clone + Send + Sync + 'static>(
        &self,
        registration_id: usize,
    ) -> Option<(E, E)> {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .find(|entry| entry.registration_id == registration_id)
            .and_then(|entry| entry.snapshots.downcast_ref::<TrackingSnapshots<E>>())
            .map(|snapshots| (snapshots.original.clone(), snapshots.current.clone()))
    }

    pub(crate) fn has_persisted_key<E: Entity>(&self, key: &crate::PersistedKey) -> bool {
        let identity =
            TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Persisted(key.clone()));
        self.state
            .lock()
            .unwrap()
            .entries
            .iter()
            .any(|e| e.identity == identity)
    }

    pub(crate) fn current_snapshot_for_key<E: Entity + Clone + Send + Sync + 'static>(
        &self,
        key: impl Into<crate::PersistedKey>,
    ) -> Option<E> {
        let identity =
            TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Persisted(key.into()));
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        let entry = state
            .entries
            .iter_mut()
            .find(|entry| entry.identity == identity)?;

        if entry.wrapper_attached {
            unsafe {
                (entry.sync_current_from_wrapper)(&mut entry.snapshots, entry.inner_address);
            }
        }

        entry
            .snapshots
            .downcast_ref::<TrackingSnapshots<E>>()
            .map(|snapshots| snapshots.current.clone())
    }

    pub fn clear(&self) {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .clear();
    }

    pub(crate) fn tracked_for<E: Entity>(self: &Arc<Self>) -> Vec<RegisteredTracked<E>> {
        let state = self.state.lock().expect("tracking registry mutex poisoned");

        state
            .entries
            .iter()
            .filter(|entry| entry.entity_type_id == TypeId::of::<E>())
            .map(|entry| RegisteredTracked::<E> {
                registration_id: entry.registration_id,
                inner_address: entry.inner_address,
                tracking_registry: Arc::clone(self),
                _entity: PhantomData,
            })
            .collect()
    }

    pub(crate) fn update_persisted_identity<E: Entity>(
        &self,
        registration_id: usize,
        key: impl Into<crate::PersistedKey>,
    ) -> Result<(), OrmError> {
        let key = key.into();
        let identity =
            TrackedIdentity::for_entity::<E>(TrackedPrimaryKeyIdentity::Persisted(key.clone()));
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");

        let target_index = state
            .entries
            .iter()
            .position(|entry| entry.registration_id == registration_id)
            .ok_or_else(|| OrmError::execution("tracked entity registration was not found"))?;

        if state
            .entries
            .iter()
            .any(|entry| entry.registration_id != registration_id && entry.identity == identity)
        {
            return Err(OrmError::compile(format!(
                "entity `{}` with primary key value `{:?}` is already tracked in this context",
                E::metadata().rust_name,
                key
            )));
        }

        state.entries[target_index].identity = identity;
        Ok(())
    }

    pub fn entry_count(&self) -> usize {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .len()
    }

    pub fn registrations(&self) -> Vec<TrackedEntityRegistration> {
        self.state
            .lock()
            .expect("tracking registry mutex poisoned")
            .entries
            .iter()
            .map(|entry| TrackedEntityRegistration {
                entry_id: entry.registration_id,
                entity_rust_name: entry.entity_rust_name,
                state: entry.state,
            })
            .collect()
    }

    #[doc(hidden)]
    pub fn registered_current_values_for_metadata<E>(
        &self,
        metadata: &'static EntityMetadata,
    ) -> Vec<(usize, E)>
    where
        E: Clone + Send + Sync + 'static,
    {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        state
            .entries
            .iter_mut()
            .filter_map(|entry| {
                if entry.entity_rust_name != metadata.rust_name
                    || entry.identity.schema != metadata.schema
                    || entry.identity.table != metadata.table
                {
                    return None;
                }

                if entry.wrapper_attached {
                    unsafe {
                        (entry.sync_current_from_wrapper)(
                            &mut entry.snapshots,
                            entry.inner_address,
                        );
                    }
                }

                entry
                    .snapshots
                    .downcast_ref::<TrackingSnapshots<E>>()
                    .map(|snapshots| (entry.registration_id, snapshots.current.clone()))
            })
            .collect()
    }

    #[allow(dead_code)]
    #[doc(hidden)]
    pub fn reconcile_relationship_commands(
        &self,
        commands: &[RelationshipCommand],
    ) -> Result<RelationshipReconciliationPlan, OrmError> {
        let mut state = self.state.lock().expect("tracking registry mutex poisoned");
        let mut plan = RelationshipReconciliationPlan::default();

        for command in commands {
            match &command.kind {
                RelationshipCommandKind::AttachNew {
                    principal_registration_id,
                    dependent_registration_id,
                } => {
                    let principal_state = state.entry_state(*principal_registration_id)?;
                    if principal_state == EntityState::Deleted {
                        return Err(relationship_conflict_error(
                            "cannot attach a new dependent to a principal marked Deleted",
                        ));
                    }

                    if principal_state == EntityState::Added {
                        plan.bind_new_principal(
                            *dependent_registration_id,
                            *principal_registration_id,
                            &command.relationship_values,
                        )?;
                    }

                    let dependent_state = state.entry_state(*dependent_registration_id)?;
                    match dependent_state {
                        EntityState::Added => {
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Insert,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Deleted => {
                            return Err(relationship_conflict_error(
                                "cannot attach a dependent marked Deleted",
                            ));
                        }
                        EntityState::Unchanged | EntityState::Modified => {
                            return Err(relationship_conflict_error(format!(
                                "attaching a new dependent requires an Added tracked entity; registration `{}` is {:?}",
                                dependent_registration_id, dependent_state
                            )));
                        }
                    }
                }
                RelationshipCommandKind::Move {
                    from_principal_registration_id,
                    to_principal_registration_id,
                    dependent_registration_id,
                } => {
                    if let Some(from_principal_registration_id) = from_principal_registration_id {
                        state.entry_state(*from_principal_registration_id)?;
                    }

                    let to_principal_state = state.entry_state(*to_principal_registration_id)?;
                    if to_principal_state == EntityState::Deleted {
                        return Err(relationship_conflict_error(
                            "cannot move a dependent to a principal marked Deleted",
                        ));
                    }

                    if to_principal_state == EntityState::Added {
                        plan.bind_new_principal(
                            *dependent_registration_id,
                            *to_principal_registration_id,
                            &command.relationship_values,
                        )?;
                    }

                    let dependent_index = state.entry_index_or_error(*dependent_registration_id)?;
                    let dependent_state = state.entries[dependent_index].state;
                    match dependent_state {
                        EntityState::Added => {
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Insert,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Unchanged => {
                            state.set_entry_state(dependent_index, EntityState::Modified);
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Update,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Modified => {
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Update,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Deleted => {
                            return Err(relationship_conflict_error(
                                "cannot move a dependent marked Deleted",
                            ));
                        }
                    }
                }
                RelationshipCommandKind::Remove {
                    principal_registration_id,
                    dependent_registration_id,
                    required,
                } => {
                    state.entry_state(*principal_registration_id)?;
                    let dependent_index = state.entry_index_or_error(*dependent_registration_id)?;
                    let dependent_state = state.entries[dependent_index].state;

                    if dependent_state == EntityState::Deleted {
                        plan.push_or_merge(ReconciledRelationshipOperation {
                            registration_id: *dependent_registration_id,
                            kind: ReconciledRelationshipOperationKind::Delete,
                            relationship_values: Vec::new(),
                        })?;
                        continue;
                    }

                    if *required {
                        return Err(relationship_conflict_error(
                            "cannot remove a dependent from a required relationship unless the dependent is explicitly marked Deleted",
                        ));
                    }

                    match dependent_state {
                        EntityState::Added => {
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Insert,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Unchanged => {
                            state.set_entry_state(dependent_index, EntityState::Modified);
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Update,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Modified => {
                            plan.push_or_merge(ReconciledRelationshipOperation {
                                registration_id: *dependent_registration_id,
                                kind: ReconciledRelationshipOperationKind::Update,
                                relationship_values: command.relationship_values.clone(),
                            })?;
                        }
                        EntityState::Deleted => {
                            unreachable!("Deleted dependents are skipped above")
                        }
                    }
                }
            }
        }

        Ok(plan)
    }
}

#[doc(hidden)]
pub fn save_changes_operation_plan(
    entities: &[&'static EntityMetadata],
) -> Result<SaveChangesOperationPlan, OrmError> {
    let insert_order = topological_entity_order(entities)?;
    let mut delete_order = insert_order.clone();
    delete_order.reverse();

    Ok(SaveChangesOperationPlan {
        added_order: insert_order.clone(),
        modified_order: insert_order,
        deleted_order: delete_order,
    })
}

impl SaveChangesOperationPlan {
    pub fn added_order(&self) -> &[usize] {
        &self.added_order
    }

    pub fn modified_order(&self) -> &[usize] {
        &self.modified_order
    }

    pub fn deleted_order(&self) -> &[usize] {
        &self.deleted_order
    }
}

fn topological_entity_order(entities: &[&'static EntityMetadata]) -> Result<Vec<usize>, OrmError> {
    let mut outgoing_edges = vec![Vec::<usize>::new(); entities.len()];
    let mut incoming_edge_count = vec![0usize; entities.len()];

    for (child_index, child) in entities.iter().enumerate() {
        for foreign_key in child.foreign_keys {
            if foreign_key.columns.len() != 1 || foreign_key.referenced_columns.len() != 1 {
                continue;
            }

            let Some(parent_index) = entities.iter().position(|candidate| {
                candidate.schema == foreign_key.referenced_schema
                    && candidate.table == foreign_key.referenced_table
            }) else {
                continue;
            };

            if parent_index == child_index || outgoing_edges[parent_index].contains(&child_index) {
                continue;
            }

            outgoing_edges[parent_index].push(child_index);
            incoming_edge_count[child_index] += 1;
        }
    }

    let mut order = Vec::with_capacity(entities.len());
    let mut ready: Vec<usize> = incoming_edge_count
        .iter()
        .enumerate()
        .filter_map(|(index, count)| (*count == 0).then_some(index))
        .collect();

    while !ready.is_empty() {
        ready.sort_unstable();
        let entity_index = ready.remove(0);
        order.push(entity_index);

        for child_index in &outgoing_edges[entity_index] {
            incoming_edge_count[*child_index] -= 1;
            if incoming_edge_count[*child_index] == 0 {
                ready.push(*child_index);
            }
        }
    }

    if order.len() != entities.len() {
        return Err(OrmError::compile(
            "save_changes cannot determine a deterministic order for tracked operations because the context contains a foreign-key cycle",
        ));
    }

    Ok(order)
}

impl TrackingRegistryState {
    fn entry_index(&self, registration_id: usize) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.registration_id == registration_id)
    }

    #[allow(dead_code)]
    fn entry_index_or_error(&self, registration_id: usize) -> Result<usize, OrmError> {
        self.entry_index(registration_id).ok_or_else(|| {
            relationship_conflict_error(format!(
                "relationship command references unknown tracked registration `{registration_id}`"
            ))
        })
    }

    #[allow(dead_code)]
    fn entry_state(&self, registration_id: usize) -> Result<EntityState, OrmError> {
        let entry_index = self.entry_index_or_error(registration_id)?;
        Ok(self.entries[entry_index].state)
    }

    fn set_entry_state(&mut self, entry_index: usize, state: EntityState) {
        let entry = &mut self.entries[entry_index];
        entry.state = state;
        if entry.wrapper_attached {
            unsafe {
                (entry.set_wrapper_state)(entry.inner_address, state);
            }
        }
    }

    fn push_registration<E: Entity + Clone>(
        &mut self,
        tracked: &Tracked<E>,
        identity: TrackedIdentity,
    ) -> usize {
        let registration_id = self.next_registration_id;
        self.next_registration_id += 1;
        self.entries.push(TrackingRegistration {
            loaded_paths: Default::default(),
            registration_id,
            identity,
            entity_type_id: TypeId::of::<E>(),
            entity_rust_name: E::metadata().rust_name,
            inner_address: tracked.inner.as_ref() as *const TrackedInner<E> as usize,
            wrapper_attached: true,
            transaction_writes: 0,
            release_on_commit: false,
            state: tracked.inner.state,
            snapshots: Box::new(TrackingSnapshots::<E> {
                original: tracked.inner.original.clone(),
                current: tracked.inner.current.clone(),
            }),
            sync_current_from_wrapper: sync_current_snapshot_from_wrapper::<E>,
            set_wrapper_state: set_wrapper_state::<E>,
        });
        registration_id
    }
}

impl TrackedIdentity {
    fn for_entity<E: Entity>(primary_key: TrackedPrimaryKeyIdentity) -> Self {
        let metadata = E::metadata();
        Self {
            entity_type_id: TypeId::of::<E>(),
            entity_rust_name: metadata.rust_name,
            schema: metadata.schema,
            table: metadata.table,
            primary_key,
        }
    }
}

impl<E: Clone + Send + Sync + 'static> RegisteredTracked<E> {
    pub(crate) fn registration_id(&self) -> usize {
        self.registration_id
    }

    pub(crate) fn state(&self) -> EntityState {
        self.tracking_registry
            .state_of(self.registration_id)
            .unwrap_or_else(|| unsafe { (&*(self.inner_address as *const TrackedInner<E>)).state })
    }

    pub(crate) fn current_clone(&self) -> E {
        self.sync_current_snapshot_from_wrapper();
        self.tracking_registry
            .current_snapshot_of::<E>(self.registration_id)
            .unwrap_or_else(|| unsafe {
                (&*(self.inner_address as *const TrackedInner<E>))
                    .current
                    .clone()
            })
    }

    fn sync_current_snapshot_from_wrapper(&self) {
        self.tracking_registry
            .sync_current_snapshot_from_wrapper(self.registration_id);
    }

    pub(crate) fn on_transaction_completion(&self, deleting: bool) -> Box<dyn FnOnce(bool) + Send> {
        let registry = Arc::clone(&self.tracking_registry);
        let id = self.registration_id;
        let original = self.original_clone();
        let current = self.current_clone();
        let state = self.state();
        let identity = {
            let mut entries = registry.state.lock().unwrap();
            let entry = entries
                .entries
                .iter_mut()
                .find(|entry| entry.registration_id == id)
                .unwrap();
            entry.transaction_writes += 1;
            entry.identity.clone()
        };
        Box::new(move |committed| {
            let mut registry_state = registry.state.lock().unwrap();
            let Some(index) = registry_state.entry_index(id) else {
                return;
            };
            let entry = &mut registry_state.entries[index];
            entry.transaction_writes -= 1;
            if committed {
                if deleting || (entry.transaction_writes == 0 && entry.release_on_commit) {
                    registry_state.entries.remove(index);
                }
                return;
            }
            entry.release_on_commit = false;
            entry.identity = identity;
            entry.state = state;
            if entry.wrapper_attached {
                // Registration maintains the live wrapper address under this mutex;
                // dropping or reattaching a wrapper updates the same entry.
                let inner = unsafe { &mut *(entry.inner_address as *mut TrackedInner<E>) };
                inner.original = original.clone();
                inner.current = current.clone();
                inner.state = state;
            }
            entry.snapshots = Box::new(TrackingSnapshots { original, current });
        })
    }

    pub(crate) fn original_clone(&self) -> E {
        self.tracking_registry
            .original_snapshot_of::<E>(self.registration_id)
            .expect("registered entity must have an original snapshot")
    }

    pub(crate) fn validated_key(&self, current: &E) -> Result<crate::PersistedKey, OrmError>
    where
        E: crate::EntityPrimaryKey,
    {
        let key = unchanged_key(&self.original_clone(), current)?;
        let state = self.tracking_registry.state.lock().unwrap();
        if state.entries.iter().find(|e| e.registration_id == self.registration_id)
            .is_some_and(|e| matches!(&e.identity.primary_key, TrackedPrimaryKeyIdentity::Persisted(registered) if registered != &key)) {
            return Err(OrmError::compile(format!("tracked primary key of `{}` differs from registered identity", E::metadata().rust_name)));
        }
        Ok(key)
    }

    pub(crate) fn accept_current(&self) {
        let current = self.current_clone();
        if self
            .tracking_registry
            .is_wrapper_attached(self.registration_id)
        {
            unsafe {
                let inner = self.inner_address as *mut TrackedInner<E>;
                (*inner).original = current.clone();
                (*inner).state = EntityState::Unchanged;
            }
        }
        self.tracking_registry
            .set_snapshots(self.registration_id, current.clone(), current);
        self.tracking_registry
            .set_state(self.registration_id, EntityState::Unchanged);
    }

    pub(crate) fn sync_persisted(&self, persisted: E) {
        let mut state = self
            .tracking_registry
            .state
            .lock()
            .expect("tracking registry mutex poisoned");
        let Some(index) = state.entry_index(self.registration_id) else {
            return;
        };
        let entry = &mut state.entries[index];
        if entry.wrapper_attached {
            // Drop and reattachment update the live address under this registry lock.
            let inner = unsafe { &mut *(entry.inner_address as *mut TrackedInner<E>) };
            inner.original = persisted.clone();
            inner.current = persisted.clone();
            inner.state = EntityState::Unchanged;
        }
        entry.snapshots = Box::new(TrackingSnapshots {
            original: persisted.clone(),
            current: persisted,
        });
        entry.state = EntityState::Unchanged;
    }

    pub(crate) fn replace_current_snapshot(&self, current: E) {
        if self
            .tracking_registry
            .is_wrapper_attached(self.registration_id)
        {
            unsafe {
                let inner = self.inner_address as *mut TrackedInner<E>;
                (*inner).current = current.clone();
            }
        }

        let original = self
            .tracking_registry
            .original_snapshot_of::<E>(self.registration_id)
            .unwrap_or_else(|| current.clone());
        self.tracking_registry
            .set_snapshots(self.registration_id, original, current);
    }
}

impl<E: EntityPersist + Clone + Send + Sync + 'static> RegisteredTracked<E> {
    pub(crate) fn has_persisted_changes(&self) -> bool {
        self.sync_current_snapshot_from_wrapper();
        self.tracking_registry
            .snapshot_pair_of::<E>(self.registration_id)
            .map(|(original, current)| E::has_persisted_changes(&original, &current))
            .unwrap_or_else(|| unsafe {
                let inner = &*(self.inner_address as *const TrackedInner<E>);
                E::has_persisted_changes(&inner.original, &inner.current)
            })
    }
}

fn unchanged_key<E: crate::EntityPrimaryKey>(
    original: &E,
    current: &E,
) -> Result<crate::PersistedKey, OrmError> {
    let key = original.persisted_key()?;
    if key != current.persisted_key()? {
        return Err(OrmError::compile(format!(
            "tracked primary key of `{}` cannot be changed",
            E::metadata().rust_name
        )));
    }
    Ok(key)
}

fn duplicate_live_identity_error<E: Entity>(key: &crate::PersistedKey) -> OrmError {
    OrmError::compile(format!(
        "entity `{}` with primary key value `{:?}` already has a live tracked handle in this context; detach or drop the existing handle before loading it again",
        E::metadata().rust_name,
        key
    ))
}

#[allow(dead_code)]
fn relationship_conflict_error(message: impl Into<String>) -> OrmError {
    OrmError::compile(message)
}

#[allow(dead_code)]
fn required_relationship_identity(
    identity: Option<&crate::RelationshipTrackedIdentity>,
    operation: &str,
) -> Result<usize, OrmError> {
    identity
        .map(crate::RelationshipTrackedIdentity::registration_id)
        .ok_or_else(|| {
            relationship_conflict_error(format!(
                "relationship {operation} mutation requires a tracked related entity identity",
            ))
        })
}

#[allow(dead_code)]
fn principal_registration_id(context: &RelationshipCommandBatchContext) -> Result<usize, OrmError> {
    match &context.root {
        RelationshipCommandBatchRoot::Principal {
            registration_id, ..
        } => Ok(*registration_id),
        RelationshipCommandBatchRoot::Dependent { .. } => Err(relationship_conflict_error(
            "collection relationship mutations must be collected from the principal side",
        )),
    }
}

#[allow(dead_code)]
pub(crate) fn principal_relationship_values(
    context: &RelationshipCommandBatchContext,
) -> Result<(usize, Vec<ColumnValue>), OrmError> {
    match &context.root {
        RelationshipCommandBatchRoot::Principal {
            registration_id,
            set_relationship_values,
        } => Ok((*registration_id, set_relationship_values.clone())),
        RelationshipCommandBatchRoot::Dependent { .. } => Err(relationship_conflict_error(
            "collection relationship mutations must be collected from the principal side",
        )),
    }
}

#[allow(dead_code)]
fn dependent_registration_id(context: &RelationshipCommandBatchContext) -> Result<usize, OrmError> {
    match &context.root {
        RelationshipCommandBatchRoot::Dependent {
            registration_id, ..
        } => Ok(*registration_id),
        RelationshipCommandBatchRoot::Principal { .. } => Err(relationship_conflict_error(
            "dependent-side relationship mutations must be collected from the dependent side",
        )),
    }
}

#[allow(dead_code)]
fn relationship_values_for_principal(
    context: &RelationshipCommandBatchContext,
    principal_registration_id: usize,
) -> Result<Vec<ColumnValue>, OrmError> {
    let RelationshipCommandBatchRoot::Dependent {
        principal_relationship_values,
        ..
    } = &context.root
    else {
        return Err(relationship_conflict_error(
            "principal relationship values are only available for dependent-side mutations",
        ));
    };

    principal_relationship_values
        .iter()
        .find(|values| values.principal_registration_id == principal_registration_id)
        .map(|values| values.relationship_values.clone())
        .ok_or_else(|| {
            relationship_conflict_error(
                "dependent-side relationship mutation references a principal without FK values",
            )
        })
}

#[allow(dead_code)]
fn append_navigation_set_commands(
    commands: &mut Vec<RelationshipCommand>,
    context: &RelationshipCommandBatchContext,
    previous: &Option<crate::RelationshipTrackedIdentity>,
    current: &Option<crate::RelationshipTrackedIdentity>,
) -> Result<(), OrmError> {
    match &context.root {
        RelationshipCommandBatchRoot::Principal {
            registration_id,
            set_relationship_values,
        } => match (previous, current) {
            (Some(previous), Some(current)) => {
                commands.push(RelationshipCommand::remove_dependent(
                    *registration_id,
                    previous.registration_id(),
                    context.required,
                    context.clear_relationship_values.clone(),
                ));
                commands.push(RelationshipCommand::attach_new_dependent(
                    *registration_id,
                    current.registration_id(),
                    set_relationship_values.clone(),
                ));
            }
            (None, Some(current)) => {
                commands.push(RelationshipCommand::attach_new_dependent(
                    *registration_id,
                    current.registration_id(),
                    set_relationship_values.clone(),
                ));
            }
            (Some(previous), None) => {
                commands.push(RelationshipCommand::remove_dependent(
                    *registration_id,
                    previous.registration_id(),
                    context.required,
                    context.clear_relationship_values.clone(),
                ));
            }
            (None, None) => {}
        },
        RelationshipCommandBatchRoot::Dependent { .. } => {
            let dependent_registration_id = dependent_registration_id(context)?;
            match (previous, current) {
                (Some(previous), Some(current)) => {
                    let current_principal_registration_id = current.registration_id();
                    commands.push(RelationshipCommand::move_dependent(
                        Some(previous.registration_id()),
                        current_principal_registration_id,
                        dependent_registration_id,
                        relationship_values_for_principal(
                            context,
                            current_principal_registration_id,
                        )?,
                    ));
                }
                (None, Some(current)) => {
                    let principal_registration_id = current.registration_id();
                    commands.push(RelationshipCommand::attach_new_dependent(
                        principal_registration_id,
                        dependent_registration_id,
                        relationship_values_for_principal(context, principal_registration_id)?,
                    ));
                }
                (Some(previous), None) => {
                    commands.push(RelationshipCommand::remove_dependent(
                        previous.registration_id(),
                        dependent_registration_id,
                        context.required,
                        context.clear_relationship_values.clone(),
                    ));
                }
                (None, None) => {}
            }
        }
    }

    Ok(())
}

unsafe fn sync_current_snapshot_from_wrapper<E: Clone + Send + Sync + 'static>(
    snapshots: &mut Box<dyn Any + Send + Sync>,
    inner_address: usize,
) {
    let Some(snapshots) = snapshots.downcast_mut::<TrackingSnapshots<E>>() else {
        return;
    };
    let inner = unsafe { &*(inner_address as *const TrackedInner<E>) };
    snapshots.current = inner.current.clone();
}

unsafe fn set_wrapper_state<E>(inner_address: usize, state: EntityState) {
    let inner = unsafe { &mut *(inner_address as *mut TrackedInner<E>) };
    inner.state = state;
}

impl<T: Clone> Clone for Tracked<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Box::new(TrackedInner {
                original: self.original().clone(),
                current: self.current().clone(),
                state: self.state(),
            }),
            registration_id: None,
            tracking_registry: None,
        }
    }
}

impl<T: core::fmt::Debug> core::fmt::Debug for Tracked<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Tracked")
            .field("original", self.original())
            .field("current", self.current())
            .field("state", &self.state())
            .finish()
    }
}

impl<T: PartialEq> PartialEq for Tracked<T> {
    fn eq(&self, other: &Self) -> bool {
        self.original() == other.original()
            && self.current() == other.current()
            && self.state() == other.state()
    }
}

impl<T: Eq> Eq for Tracked<T> {}

impl<T> Drop for Tracked<T> {
    fn drop(&mut self) {
        if let (Some(registration_id), Some(registry)) =
            (self.registration_id.take(), self.tracking_registry.take())
        {
            if matches!(
                self.inner.state,
                EntityState::Added | EntityState::Modified | EntityState::Deleted
            ) {
                registry.detach_wrapper(registration_id);
            } else {
                registry.drop_unchanged_wrapper(registration_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EntityState, ReconciledRelationshipOperationKind, RelationshipCommand,
        RelationshipCommandBatchContext, RelationshipPrincipalValues, Tracked,
        TrackedEntityRegistration, TrackingRegistry, relationship_commands_from_batch,
        save_changes_operation_plan,
    };
    use crate::{EntityPersist, EntityPersistMode};
    use crate::{
        RelationshipCollectionIdentityChange, RelationshipMutationBatch,
        RelationshipMutationIdentityChange, RelationshipNavigationIdentityChange,
        RelationshipTrackedIdentity,
    };
    use sql_orm_core::{
        ColumnValue, Entity, EntityMetadata, ForeignKeyMetadata, NavigationKind,
        NavigationMetadata, OrmError, OrmErrorKind, PrimaryKeyMetadata, ReferentialAction,
        SqlValue,
    };
    use std::sync::Arc;

    #[derive(Clone)]
    struct DummyEntity;

    #[derive(Clone)]
    struct DummyEntityAlias;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SnapshotEntity {
        name: String,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SnapshotEntityAlias {
        name: String,
    }

    static DUMMY_ENTITY_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "DummyEntity",
        schema: "dbo",
        table: "dummy_entities",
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

    static ORDER_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "Order",
        schema: "sales",
        table: "orders",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &["id"],
        },
        indexes: &[],
        foreign_keys: &[],
        navigations: &[],
    };

    static ORDER_ITEM_FOREIGN_KEYS: [ForeignKeyMetadata; 1] = [ForeignKeyMetadata::new(
        "fk_order_items_orders",
        &["order_id"],
        "sales",
        "orders",
        &["id"],
        ReferentialAction::NoAction,
        ReferentialAction::NoAction,
    )];

    static ORDER_ITEM_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "OrderItem",
        schema: "sales",
        table: "order_items",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &["id"],
        },
        indexes: &[],
        foreign_keys: &ORDER_ITEM_FOREIGN_KEYS,
        navigations: &[],
    };

    static ORDER_ITEMS_NAVIGATION: NavigationMetadata = NavigationMetadata::new(
        "items",
        NavigationKind::HasMany,
        "OrderItem",
        "sales",
        "order_items",
        &["id"],
        &["order_id"],
        Some("fk_order_items_orders"),
    );

    static ORDER_NAVIGATION: NavigationMetadata = NavigationMetadata::new(
        "order",
        NavigationKind::BelongsTo,
        "Order",
        "sales",
        "orders",
        &["order_id"],
        &["id"],
        Some("fk_order_items_orders"),
    );

    static COMPOSITE_NAVIGATION: NavigationMetadata = NavigationMetadata::new(
        "composite",
        NavigationKind::HasMany,
        "Composite",
        "sales",
        "composite",
        &["tenant_id", "id"],
        &["tenant_id", "order_id"],
        Some("fk_composite_orders"),
    );

    static DIRECT_MANY_TO_MANY_NAVIGATION: NavigationMetadata = NavigationMetadata::new(
        "tags",
        NavigationKind::ManyToMany,
        "Tag",
        "sales",
        "tags",
        &["id"],
        &["id"],
        None,
    );

    static CATEGORY_FOREIGN_KEYS: [ForeignKeyMetadata; 1] = [ForeignKeyMetadata::new(
        "fk_categories_parent",
        &["parent_id"],
        "catalog",
        "categories",
        &["id"],
        ReferentialAction::NoAction,
        ReferentialAction::NoAction,
    )];

    static CATEGORY_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "Category",
        schema: "catalog",
        table: "categories",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &["id"],
        },
        indexes: &[],
        foreign_keys: &CATEGORY_FOREIGN_KEYS,
        navigations: &[],
    };

    static CYCLE_A_FOREIGN_KEYS: [ForeignKeyMetadata; 1] = [ForeignKeyMetadata::new(
        "fk_cycle_a_cycle_b",
        &["cycle_b_id"],
        "dbo",
        "cycle_b",
        &["id"],
        ReferentialAction::NoAction,
        ReferentialAction::NoAction,
    )];

    static CYCLE_B_FOREIGN_KEYS: [ForeignKeyMetadata; 1] = [ForeignKeyMetadata::new(
        "fk_cycle_b_cycle_a",
        &["cycle_a_id"],
        "dbo",
        "cycle_a",
        &["id"],
        ReferentialAction::NoAction,
        ReferentialAction::NoAction,
    )];

    static CYCLE_A_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "CycleA",
        schema: "dbo",
        table: "cycle_a",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &["id"],
        },
        indexes: &[],
        foreign_keys: &CYCLE_A_FOREIGN_KEYS,
        navigations: &[],
    };

    static CYCLE_B_METADATA: EntityMetadata = EntityMetadata {
        rust_name: "CycleB",
        schema: "dbo",
        table: "cycle_b",
        renamed_from: None,
        columns: &[],
        primary_key: PrimaryKeyMetadata {
            name: None,
            columns: &["id"],
        },
        indexes: &[],
        foreign_keys: &CYCLE_B_FOREIGN_KEYS,
        navigations: &[],
    };

    impl Entity for DummyEntity {
        fn metadata() -> &'static EntityMetadata {
            &DUMMY_ENTITY_METADATA
        }
    }

    impl Entity for DummyEntityAlias {
        fn metadata() -> &'static EntityMetadata {
            &DUMMY_ENTITY_METADATA
        }
    }

    impl Entity for SnapshotEntity {
        fn metadata() -> &'static EntityMetadata {
            &DUMMY_ENTITY_METADATA
        }
    }

    impl Entity for SnapshotEntityAlias {
        fn metadata() -> &'static EntityMetadata {
            &DUMMY_ENTITY_METADATA
        }
    }

    fn tracked_loaded_dummy(registry: &Arc<TrackingRegistry>, key: i64) -> Tracked<DummyEntity> {
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked
            .attach_registry_loaded(Arc::clone(registry), SqlValue::I64(key))
            .unwrap();
        tracked
    }

    fn tracked_added_dummy(registry: &Arc<TrackingRegistry>) -> Tracked<DummyEntity> {
        let mut tracked = Tracked::from_added(DummyEntity);
        tracked.attach_registry_added(Arc::clone(registry));
        tracked
    }

    fn relation_value(value: SqlValue) -> ColumnValue {
        ColumnValue {
            column_name: "parent_id",
            value,
        }
    }

    impl EntityPersist for SnapshotEntity {
        fn persist_mode(&self) -> Result<EntityPersistMode, OrmError> {
            Ok(EntityPersistMode::Update(SqlValue::I64(1)))
        }

        fn insert_values(&self) -> Vec<ColumnValue> {
            Vec::new()
        }

        fn update_changes(&self) -> Vec<ColumnValue> {
            vec![ColumnValue::new(
                "name",
                SqlValue::String(self.name.clone()),
            )]
        }

        fn concurrency_token(&self) -> Result<Option<SqlValue>, OrmError> {
            Ok(None)
        }

        fn sync_persisted(&mut self, persisted: Self) {
            *self = persisted;
        }
    }

    #[test]
    fn tracked_loaded_value_keeps_original_and_current_snapshots() {
        let tracked = Tracked::from_loaded(String::from("Ana"));

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(tracked.original(), "Ana");
        assert_eq!(tracked.current(), "Ana");
    }

    #[test]
    fn tracked_added_value_starts_in_added_state() {
        let tracked = Tracked::from_added(String::from("Luis"));

        assert_eq!(tracked.state(), EntityState::Added);
        assert_eq!(tracked.original(), "Luis");
        assert_eq!(tracked.current(), "Luis");
    }

    #[test]
    fn tracked_can_release_current_value() {
        let tracked = Tracked::from_loaded(String::from("Maria"));

        assert_eq!(tracked.into_current(), "Maria");
    }

    #[test]
    fn into_current_consumes_registered_wrapper_and_unregisters_it() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));

        assert_eq!(registry.entry_count(), 1);

        let _current = tracked.into_current();

        assert_eq!(registry.entry_count(), 0);
    }

    #[test]
    fn cloned_tracked_wrapper_is_detached_from_original_registry_entry() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut original = Tracked::from_loaded(DummyEntity);
        original.attach_registry(Arc::clone(&registry));
        original.mark_modified();

        let clone = original.clone();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(clone.state(), EntityState::Modified);

        drop(clone);

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Modified);
    }

    #[test]
    fn mutable_access_transitions_loaded_entity_to_modified() {
        let mut tracked = Tracked::from_loaded(String::from("Ana"));

        tracked.push_str(" Maria");

        assert_eq!(tracked.state(), EntityState::Modified);
        assert_eq!(tracked.original(), "Ana");
        assert_eq!(tracked.current(), "Ana Maria");
    }

    #[test]
    fn current_mut_transitions_loaded_entity_to_modified() {
        let mut tracked = Tracked::from_loaded(String::from("Luis"));

        tracked.current_mut().push_str(" Alberto");

        assert_eq!(tracked.state(), EntityState::Modified);
        assert_eq!(tracked.original(), "Luis");
        assert_eq!(tracked.current(), "Luis Alberto");
    }

    #[test]
    fn explicit_mark_modified_transitions_unchanged_only() {
        let mut loaded = Tracked::from_loaded(String::from("Ana"));
        loaded.mark_modified();

        let mut added = Tracked::from_added(String::from("Luis"));
        added.mark_modified();

        let mut deleted = Tracked::from_loaded(String::from("Maria"));
        deleted.mark_deleted();
        deleted.mark_modified();

        assert_eq!(loaded.state(), EntityState::Modified);
        assert_eq!(added.state(), EntityState::Added);
        assert_eq!(deleted.state(), EntityState::Deleted);
    }

    #[test]
    fn explicit_mark_deleted_transitions_wrapper_to_deleted() {
        let mut tracked = Tracked::from_loaded(String::from("Ana"));

        tracked.mark_deleted();

        assert_eq!(tracked.state(), EntityState::Deleted);
    }

    #[test]
    fn explicit_mark_unchanged_accepts_current_snapshot() {
        let mut tracked = Tracked::from_loaded(String::from("Ana"));
        tracked.current_mut().push_str(" Maria");

        tracked.mark_unchanged();

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(tracked.original(), "Ana Maria");
        assert_eq!(tracked.current(), "Ana Maria");
    }

    #[test]
    fn explicit_mark_unchanged_restores_deleted_wrapper_with_current_snapshot() {
        let mut tracked = Tracked::from_loaded(String::from("Ana"));
        tracked.current_mut().push_str(" Maria");
        tracked.mark_deleted();

        tracked.mark_unchanged();

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(tracked.original(), "Ana Maria");
        assert_eq!(tracked.current(), "Ana Maria");
    }

    #[test]
    fn explicit_mark_unchanged_on_registered_wrapper_updates_registry_state() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));
        tracked.mark_deleted();

        tracked.mark_unchanged();

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
    }

    #[test]
    fn mark_deleted_transitions_any_registered_entity_to_deleted() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));

        tracked.mark_deleted();

        assert_eq!(tracked.state(), EntityState::Deleted);
        assert_eq!(registry.registrations()[0].state, EntityState::Deleted);
    }

    #[test]
    fn mark_deleted_on_added_registered_entry_cancels_pending_insert() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_added(DummyEntity);
        tracked.attach_registry_added(Arc::clone(&registry));

        tracked.mark_deleted();

        assert_eq!(tracked.state(), EntityState::Deleted);
        assert_eq!(registry.entry_count(), 0);
    }

    #[test]
    fn mutable_access_keeps_added_state_for_new_entities() {
        let mut tracked = Tracked::from_added(String::from("Maria"));

        tracked.push_str(" Fernanda");

        assert_eq!(tracked.state(), EntityState::Added);
        assert_eq!(tracked.original(), "Maria");
        assert_eq!(tracked.current(), "Maria Fernanda");
    }

    #[test]
    fn tracking_registry_records_loaded_entities() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);

        tracked
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(
            registry.registrations(),
            vec![TrackedEntityRegistration {
                entry_id: 0,
                entity_rust_name: "DummyEntity",
                state: EntityState::Unchanged,
            }]
        );
    }

    #[test]
    fn tracking_registry_records_added_entities() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_added(DummyEntity);

        tracked.attach_registry(Arc::clone(&registry));

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(
            registry.registrations(),
            vec![TrackedEntityRegistration {
                entry_id: 0,
                entity_rust_name: "DummyEntity",
                state: EntityState::Added,
            }]
        );
    }

    #[test]
    fn tracking_registry_diagnostics_expose_stable_entry_ids() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_added(DummyEntity);
        let mut second = Tracked::from_added(DummyEntity);

        first.attach_registry_added(Arc::clone(&registry));
        second.attach_registry_added(Arc::clone(&registry));

        let registrations = registry.registrations();

        assert_eq!(registrations.len(), 2);
        assert_eq!(registrations[0].entry_id, 0);
        assert_eq!(registrations[1].entry_id, 1);
        assert_eq!(registrations[0].entity_rust_name, "DummyEntity");
        assert_eq!(registrations[1].entity_rust_name, "DummyEntity");
    }

    #[test]
    fn tracking_registry_diagnostic_entry_ids_are_not_reused_after_unregister() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_added(DummyEntity);
        let mut second = Tracked::from_added(DummyEntity);

        first.attach_registry_added(Arc::clone(&registry));
        let first_registration_id = first.registration_id.expect("registered first entity");
        registry.unregister(first_registration_id);
        second.attach_registry_added(Arc::clone(&registry));

        let registrations = registry.registrations();

        assert_eq!(registrations.len(), 1);
        assert_eq!(registrations[0].entry_id, 1);
        assert_eq!(registrations[0].state, EntityState::Added);
    }

    #[test]
    fn tracking_registry_diagnostic_entry_ids_are_not_reused_after_clear() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_added(DummyEntity);
        let mut second = Tracked::from_added(DummyEntity);
        let mut third = Tracked::from_added(DummyEntity);

        first.attach_registry_added(Arc::clone(&registry));
        second.attach_registry_added(Arc::clone(&registry));
        registry.clear();
        third.attach_registry_added(Arc::clone(&registry));

        let registrations = registry.registrations();

        assert_eq!(registrations.len(), 1);
        assert_eq!(registrations[0].entry_id, 2);
        assert_eq!(registrations[0].state, EntityState::Added);
    }

    #[test]
    fn tracking_registry_owns_observable_state_for_registered_entries() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));

        tracked.inner.state = EntityState::Deleted;

        assert_eq!(tracked.state(), EntityState::Deleted);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
        assert_eq!(
            registry.tracked_for::<DummyEntity>()[0].state(),
            EntityState::Unchanged
        );

        tracked.mark_unchanged();

        assert_eq!(tracked.state(), EntityState::Unchanged);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
    }

    #[test]
    fn tracking_registry_owns_initial_snapshots_for_registered_entries() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked.attach_registry(Arc::clone(&registry));
        let registration_id = tracked.registration_id.expect("registered");

        tracked.inner.original.name = "wrapper original changed".to_string();
        tracked.inner.current.name = "wrapper current changed".to_string();

        assert_eq!(
            registry
                .original_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "loaded"
        );
        assert_eq!(
            registry
                .current_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "loaded"
        );
    }

    #[test]
    fn mark_unchanged_syncs_registry_owned_snapshots() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked.attach_registry(Arc::clone(&registry));
        let registration_id = tracked.registration_id.expect("registered");

        tracked.current_mut().name = "accepted".to_string();
        tracked.mark_unchanged();

        assert_eq!(
            registry
                .original_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "accepted"
        );
        assert_eq!(
            registry
                .current_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "accepted"
        );
    }

    #[test]
    fn registered_tracked_helpers_read_snapshots_from_registry() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked.attach_registry(Arc::clone(&registry));
        let registration_id = tracked.registration_id.expect("registered");

        tracked.inner.original.name = "wrapper original changed".to_string();
        tracked.inner.current.name = "changed".to_string();

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();

        assert!(registered.has_persisted_changes());
        assert_eq!(registered.current_clone().name, "changed");
        assert_eq!(
            registry
                .original_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "loaded"
        );
        assert_eq!(
            registry
                .current_snapshot_of::<SnapshotEntity>(registration_id)
                .unwrap()
                .name,
            "changed"
        );
    }

    #[test]
    fn registered_tracked_sync_persisted_updates_detached_registry_owned_snapshots() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
                .unwrap();
            tracked.current_mut().name = "changed before drop".to_string();
        }

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();
        registered.sync_persisted(SnapshotEntity {
            name: "persisted value".to_string(),
        });

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
        assert!(!registered.has_persisted_changes());
        assert_eq!(registered.current_clone().name, "persisted value");

        let mut reattached = Tracked::from_loaded(SnapshotEntity {
            name: "stale database value".to_string(),
        });
        reattached
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(reattached.state(), EntityState::Unchanged);
        assert_eq!(reattached.original().name, "persisted value");
        assert_eq!(reattached.current().name, "persisted value");
    }

    #[test]
    fn registered_tracked_accept_current_updates_detached_registry_owned_snapshots() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
                .unwrap();
            tracked.current_mut().name = "accepted detached current".to_string();
        }

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();
        assert!(registered.has_persisted_changes());

        registered.accept_current();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
        assert!(!registered.has_persisted_changes());
        assert_eq!(registered.current_clone().name, "accepted detached current");

        let mut reattached = Tracked::from_loaded(SnapshotEntity {
            name: "stale database value".to_string(),
        });
        reattached
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(reattached.state(), EntityState::Unchanged);
        assert_eq!(reattached.original().name, "accepted detached current");
        assert_eq!(reattached.current().name, "accepted detached current");
    }

    #[test]
    fn dropping_added_wrapper_detaches_handle_without_removing_registry_entry() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_added(SnapshotEntity {
                name: "new".to_string(),
            });
            tracked.attach_registry_added(Arc::clone(&registry));
            tracked.current_mut().name = "changed before drop".to_string();

            assert_eq!(registry.entry_count(), 1);
        }

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Added);
        assert_eq!(registered.current_clone().name, "changed before drop");
    }

    #[test]
    fn dropping_modified_wrapper_detaches_handle_without_removing_registry_entry() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked.attach_registry(Arc::clone(&registry));
            tracked.current_mut().name = "changed before drop".to_string();

            assert_eq!(registry.entry_count(), 1);
            assert_eq!(registry.registrations()[0].state, EntityState::Modified);
        }

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Modified);
        assert_eq!(registered.current_clone().name, "changed before drop");
        assert!(registered.has_persisted_changes());
    }

    #[test]
    fn dropping_deleted_wrapper_detaches_handle_without_removing_registry_entry() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked.attach_registry(Arc::clone(&registry));
            tracked.current_mut().name = "changed before delete".to_string();
            tracked.mark_deleted();

            assert_eq!(registry.entry_count(), 1);
            assert_eq!(registry.registrations()[0].state, EntityState::Deleted);
        }

        let registered = registry.tracked_for::<SnapshotEntity>()[0].clone();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Deleted);
        assert_eq!(registered.current_clone().name, "changed before delete");
    }

    #[test]
    fn loaded_identity_reattaches_detached_registry_entry_with_owned_snapshots() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
                .unwrap();
            tracked.current_mut().name = "changed before drop".to_string();

            assert_eq!(tracked.state(), EntityState::Modified);
            assert_eq!(registry.entry_count(), 1);
        }

        let mut reattached = Tracked::from_loaded(SnapshotEntity {
            name: "stale database value".to_string(),
        });
        reattached
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(reattached.state(), EntityState::Modified);
        assert_eq!(reattached.original().name, "loaded");
        assert_eq!(reattached.current().name, "changed before drop");
        assert_eq!(registry.registrations()[0].state, EntityState::Modified);
        assert_eq!(
            registry.tracked_for::<SnapshotEntity>()[0]
                .current_clone()
                .name,
            "changed before drop"
        );
    }

    #[test]
    fn loaded_identity_reattach_rejects_incompatible_registry_snapshots() {
        let registry = Arc::new(TrackingRegistry::default());
        let registration_id;

        {
            let mut tracked = Tracked::from_loaded(SnapshotEntity {
                name: "loaded".to_string(),
            });
            tracked
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
                .unwrap();
            tracked.current_mut().name = "changed before drop".to_string();
            registration_id = tracked.registration_id.expect("registered");
        }

        registry.set_snapshots(
            registration_id,
            SnapshotEntityAlias {
                name: "wrong original type".to_string(),
            },
            SnapshotEntityAlias {
                name: "wrong current type".to_string(),
            },
        );

        let mut reattached = Tracked::from_loaded(SnapshotEntity {
            name: "fresh database value".to_string(),
        });
        let error = reattached
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap_err();

        assert_eq!(
            error.message(),
            "tracked entity `DummyEntity` has incompatible registry snapshots"
        );
        assert_eq!(error.kind(), OrmErrorKind::Mapping);
        assert_eq!(registry.entry_count(), 1);
        assert_eq!(reattached.state(), EntityState::Unchanged);
        assert_eq!(reattached.current().name, "fresh database value");
    }

    #[test]
    fn detached_loaded_identity_can_be_registered_again() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(SnapshotEntity {
            name: "first".to_string(),
        });
        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        first.detach();

        let mut second = Tracked::from_loaded(SnapshotEntity {
            name: "second".to_string(),
        });
        second
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        let registrations = registry.registrations();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registrations[0].entry_id, 1);
        assert_eq!(second.current().name, "second");
        assert_eq!(second.state(), EntityState::Unchanged);
        assert_eq!(
            registry
                .current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7))
                .expect("newly registered identity should be available")
                .name,
            "second"
        );
    }

    #[test]
    fn cleared_loaded_identity_can_be_registered_again() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(SnapshotEntity {
            name: "first".to_string(),
        });
        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        registry.clear();

        let mut second = Tracked::from_loaded(SnapshotEntity {
            name: "second".to_string(),
        });
        second
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        let registrations = registry.registrations();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registrations[0].entry_id, 1);
        assert_eq!(second.current().name, "second");
        assert_eq!(second.state(), EntityState::Unchanged);
        assert_eq!(
            registry
                .current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7))
                .expect("newly registered identity should be available")
                .name,
            "second"
        );
    }

    #[test]
    fn tracked_for_does_not_return_stale_handles_after_clear() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(SnapshotEntity {
            name: "first".to_string(),
        });
        let mut second = Tracked::from_loaded(SnapshotEntity {
            name: "second".to_string(),
        });
        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();
        second
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(8))
            .unwrap();

        registry.clear();

        assert!(registry.tracked_for::<SnapshotEntity>().is_empty());
        assert!(registry.registrations().is_empty());
        assert_eq!(first.state(), EntityState::Unchanged);
        assert_eq!(second.state(), EntityState::Unchanged);
    }

    #[test]
    fn current_snapshot_for_key_syncs_attached_wrapper_current() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        tracked.current_mut().name = "changed through wrapper".to_string();

        let snapshot = registry
            .current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7))
            .expect("tracked identity should have a current snapshot");

        assert_eq!(snapshot.name, "changed through wrapper");
        assert_eq!(tracked.state(), EntityState::Modified);
        assert_eq!(registry.registrations()[0].state, EntityState::Modified);
    }

    #[test]
    fn current_snapshot_for_key_scopes_lookup_by_rust_type() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(
            registry.current_snapshot_for_key::<SnapshotEntityAlias>(SqlValue::I64(7)),
            None
        );
        assert_eq!(
            registry
                .current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7))
                .expect("tracked identity should have a snapshot")
                .name,
            "loaded"
        );
    }

    #[test]
    fn current_snapshot_for_key_ignores_unregistered_identity() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();
        let registration_id = tracked.registration_id.expect("registered");

        registry.unregister(registration_id);

        assert_eq!(
            registry.current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7)),
            None
        );
    }

    #[test]
    fn current_snapshot_for_key_ignores_cleared_identity() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(SnapshotEntity {
            name: "loaded".to_string(),
        });
        tracked
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        registry.clear();

        assert_eq!(
            registry.current_snapshot_for_key::<SnapshotEntity>(SqlValue::I64(7)),
            None
        );
    }

    #[test]
    fn tracking_registry_rejects_duplicate_loaded_identity() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(DummyEntity);
        let mut second = Tracked::from_loaded(DummyEntity);

        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();
        let error = second
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap_err();

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(
            error.message(),
            "entity `DummyEntity` with primary key value `I64(7)` already has a live tracked handle in this context; detach or drop the existing handle before loading it again"
        );
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn duplicate_loaded_identity_error_leaves_rejected_wrapper_detached() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(DummyEntity);

        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        {
            let mut duplicate = Tracked::from_loaded(DummyEntity);
            let error = duplicate
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
                .unwrap_err();

            assert_eq!(
                error.message(),
                "entity `DummyEntity` with primary key value `I64(7)` already has a live tracked handle in this context; detach or drop the existing handle before loading it again"
            );
            assert_eq!(error.kind(), OrmErrorKind::Compile);
            assert_eq!(duplicate.state(), EntityState::Unchanged);
            assert_eq!(registry.entry_count(), 1);
        }

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
    }

    #[test]
    fn tracking_registry_scopes_loaded_identity_by_rust_type() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_loaded(DummyEntity);
        let mut second = Tracked::from_loaded(DummyEntityAlias);

        first
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();
        second
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(7))
            .unwrap();

        assert_eq!(registry.entry_count(), 2);
    }

    #[test]
    fn tracking_registry_allows_multiple_added_entities_with_temporary_identities() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_added(DummyEntity);
        let mut second = Tracked::from_added(DummyEntity);

        first.attach_registry_added(Arc::clone(&registry));
        second.attach_registry_added(Arc::clone(&registry));

        assert_eq!(registry.entry_count(), 2);
    }

    #[test]
    fn tracking_registry_updates_temporary_identity_to_persisted_identity() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_added(DummyEntity);
        tracked.attach_registry_added(Arc::clone(&registry));

        registry
            .update_persisted_identity::<DummyEntity>(
                tracked.registration_id.expect("registered"),
                SqlValue::I64(11),
            )
            .unwrap();

        let mut duplicate = Tracked::from_loaded(DummyEntity);
        let error = duplicate
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
            .unwrap_err();

        assert!(error.message().contains("live tracked handle"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn tracking_registry_rejects_persisted_identity_update_collision_without_mutating_entry() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut existing = Tracked::from_loaded(DummyEntity);
        let mut pending = Tracked::from_added(DummyEntity);

        existing
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
            .unwrap();
        pending.attach_registry_added(Arc::clone(&registry));

        let pending_registration = pending.registration_id.expect("registered pending entity");
        let error = registry
            .update_persisted_identity::<DummyEntity>(pending_registration, SqlValue::I64(11))
            .unwrap_err();

        assert!(error.message().contains("already tracked"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert_eq!(registry.entry_count(), 2);

        let mut duplicate = Tracked::from_loaded(DummyEntity);
        let duplicate_error = duplicate
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
            .unwrap_err();
        assert!(duplicate_error.message().contains("live tracked handle"));

        registry
            .update_persisted_identity::<DummyEntity>(pending_registration, SqlValue::I64(12))
            .unwrap();

        let mut second_duplicate = Tracked::from_loaded(DummyEntity);
        let second_duplicate_error = second_duplicate
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(12))
            .unwrap_err();
        assert!(
            second_duplicate_error
                .message()
                .contains("live tracked handle")
        );
    }

    #[test]
    fn tracking_registry_rejects_persisted_identity_update_collision_with_detached_entry() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut existing = Tracked::from_loaded(SnapshotEntity {
                name: "existing".to_string(),
            });
            existing
                .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
                .unwrap();
            existing.current_mut().name = "existing changed".to_string();
        }

        let mut pending = Tracked::from_added(SnapshotEntity {
            name: "pending".to_string(),
        });
        pending.attach_registry_added(Arc::clone(&registry));
        let pending_registration = pending.registration_id.expect("registered pending entity");

        let error = registry
            .update_persisted_identity::<SnapshotEntity>(pending_registration, SqlValue::I64(11))
            .unwrap_err();

        assert_eq!(
            error.message(),
            "entity `DummyEntity` with primary key value `I64(11)` is already tracked in this context"
        );
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert_eq!(registry.entry_count(), 2);

        let mut reattached_existing = Tracked::from_loaded(SnapshotEntity {
            name: "fresh database value".to_string(),
        });
        reattached_existing
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
            .unwrap();

        assert_eq!(reattached_existing.current().name, "existing changed");

        registry
            .update_persisted_identity::<SnapshotEntity>(pending_registration, SqlValue::I64(12))
            .unwrap();

        let mut duplicate_pending = Tracked::from_loaded(SnapshotEntity {
            name: "duplicate pending".to_string(),
        });
        let duplicate_error = duplicate_pending
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(12))
            .unwrap_err();

        assert!(duplicate_error.message().contains("live tracked handle"));
    }

    #[test]
    fn tracking_registry_rejects_persisted_identity_update_for_missing_registration() {
        let registry = TrackingRegistry::default();

        let error = registry
            .update_persisted_identity::<DummyEntity>(99, SqlValue::I64(11))
            .unwrap_err();

        assert_eq!(error.message(), "tracked entity registration was not found");
        assert_eq!(error.kind(), OrmErrorKind::Execution);
    }

    #[test]
    fn tracking_registry_missing_registration_error_precedes_identity_collision() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut existing = Tracked::from_loaded(DummyEntity);
        existing
            .attach_registry_loaded(Arc::clone(&registry), SqlValue::I64(11))
            .unwrap();

        let error = registry
            .update_persisted_identity::<DummyEntity>(99, SqlValue::I64(11))
            .unwrap_err();

        assert_eq!(error.message(), "tracked entity registration was not found");
        assert_eq!(error.kind(), OrmErrorKind::Execution);
        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].entry_id, 0);
    }

    #[test]
    fn tracking_registry_clear_removes_all_entries() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut first = Tracked::from_added(DummyEntity);
        let mut second = Tracked::from_added(DummyEntity);
        first.attach_registry_added(Arc::clone(&registry));
        second.attach_registry_added(Arc::clone(&registry));

        registry.clear();

        assert_eq!(registry.entry_count(), 0);
        assert!(registry.registrations().is_empty());
    }

    #[test]
    fn detach_registry_unregisters_without_dropping_wrapper() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));

        tracked.detach_registry();

        assert_eq!(registry.entry_count(), 0);
        assert_eq!(tracked.state(), EntityState::Unchanged);
    }

    #[test]
    fn public_detach_is_idempotent_and_keeps_visible_state() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));
        tracked.mark_deleted();

        tracked.detach();
        tracked.detach();

        assert_eq!(registry.entry_count(), 0);
        assert_eq!(tracked.state(), EntityState::Deleted);
    }

    #[test]
    fn public_detach_unregisters_without_resetting_state() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));
        tracked.mark_modified();

        tracked.detach();

        assert_eq!(registry.entry_count(), 0);
        assert_eq!(tracked.state(), EntityState::Modified);
    }

    #[test]
    fn tracking_registry_unregister_missing_registration_is_noop() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut tracked = Tracked::from_loaded(DummyEntity);
        tracked.attach_registry(Arc::clone(&registry));

        registry.unregister(99);

        assert_eq!(registry.entry_count(), 1);
        assert_eq!(registry.registrations()[0].state, EntityState::Unchanged);
    }

    #[test]
    fn dropping_tracked_entity_unregisters_it_from_registry() {
        let registry = Arc::new(TrackingRegistry::default());

        {
            let mut tracked = Tracked::from_loaded(DummyEntity);
            tracked.attach_registry(Arc::clone(&registry));
            assert_eq!(registry.entry_count(), 1);
        }

        assert_eq!(registry.entry_count(), 0);
    }

    #[test]
    fn relationship_reconciliation_attaches_added_dependent_as_insert_operation() {
        let registry = Arc::new(TrackingRegistry::default());
        let principal = tracked_loaded_dummy(&registry, 1);
        let dependent = tracked_added_dummy(&registry);

        let plan = registry
            .reconcile_relationship_commands(&[RelationshipCommand::attach_new_dependent(
                principal.registration_id.expect("principal registered"),
                dependent.registration_id.expect("dependent registered"),
                vec![relation_value(SqlValue::I64(1))],
            )])
            .unwrap();

        assert_eq!(dependent.state(), EntityState::Added);
        assert_eq!(plan.operations().len(), 1);
        let operation = &plan.operations()[0];
        assert_eq!(
            operation.registration_id(),
            dependent.registration_id.expect("dependent registered")
        );
        assert_eq!(
            operation.kind(),
            ReconciledRelationshipOperationKind::Insert
        );
        assert_eq!(
            operation.relationship_values(),
            &[relation_value(SqlValue::I64(1))]
        );
    }

    #[test]
    fn relationship_batch_collection_changes_convert_to_commands_without_sql() {
        let context = RelationshipCommandBatchContext::for_principal(
            7,
            vec![relation_value(SqlValue::I64(7))],
            vec![relation_value(SqlValue::Null)],
            false,
        );
        let batch = RelationshipMutationBatch::new(
            &ORDER_ITEMS_NAVIGATION,
            vec![
                RelationshipMutationIdentityChange::Collection(
                    RelationshipCollectionIdentityChange::Added(Some(
                        RelationshipTrackedIdentity {
                            registration_id: 11,
                        },
                    )),
                ),
                RelationshipMutationIdentityChange::Collection(
                    RelationshipCollectionIdentityChange::Removed(Some(
                        RelationshipTrackedIdentity {
                            registration_id: 12,
                        },
                    )),
                ),
            ],
        );

        let commands = relationship_commands_from_batch(&batch, &context).unwrap();

        assert_eq!(commands.len(), 2);
        assert_eq!(
            commands[0].kind,
            super::RelationshipCommandKind::AttachNew {
                principal_registration_id: 7,
                dependent_registration_id: 11
            }
        );
        assert_eq!(
            commands[0].relationship_values,
            vec![relation_value(SqlValue::I64(7))]
        );
        assert_eq!(
            commands[1].kind,
            super::RelationshipCommandKind::Remove {
                principal_registration_id: 7,
                dependent_registration_id: 12,
                required: false,
            }
        );
        assert_eq!(
            commands[1].relationship_values,
            vec![relation_value(SqlValue::Null)]
        );
    }

    #[test]
    fn relationship_batch_principal_navigation_set_replaces_dependents_without_move_command() {
        let context = RelationshipCommandBatchContext::for_principal(
            20,
            vec![relation_value(SqlValue::I64(20))],
            vec![relation_value(SqlValue::Null)],
            true,
        );
        let batch = RelationshipMutationBatch::new(
            &ORDER_NAVIGATION,
            vec![
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: Some(RelationshipTrackedIdentity {
                            registration_id: 10,
                        }),
                        current: Some(RelationshipTrackedIdentity {
                            registration_id: 21,
                        }),
                    },
                ),
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: None,
                        current: Some(RelationshipTrackedIdentity {
                            registration_id: 22,
                        }),
                    },
                ),
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: Some(RelationshipTrackedIdentity {
                            registration_id: 23,
                        }),
                        current: None,
                    },
                ),
            ],
        );

        let commands = relationship_commands_from_batch(&batch, &context).unwrap();

        assert_eq!(commands.len(), 4);
        assert_eq!(
            commands[0].kind,
            super::RelationshipCommandKind::Remove {
                principal_registration_id: 20,
                dependent_registration_id: 10,
                required: true,
            }
        );
        assert_eq!(
            commands[1].kind,
            super::RelationshipCommandKind::AttachNew {
                principal_registration_id: 20,
                dependent_registration_id: 21
            }
        );
        assert_eq!(
            commands[2].kind,
            super::RelationshipCommandKind::AttachNew {
                principal_registration_id: 20,
                dependent_registration_id: 22
            }
        );
        assert_eq!(
            commands[3].kind,
            super::RelationshipCommandKind::Remove {
                principal_registration_id: 20,
                dependent_registration_id: 23,
                required: true,
            }
        );
    }

    #[test]
    fn relationship_batch_dependent_navigation_set_converts_to_move_attach_and_remove_commands() {
        let context = RelationshipCommandBatchContext::for_dependent(
            30,
            vec![
                RelationshipPrincipalValues::new(21, vec![relation_value(SqlValue::I64(21))]),
                RelationshipPrincipalValues::new(22, vec![relation_value(SqlValue::I64(22))]),
            ],
            vec![relation_value(SqlValue::Null)],
            false,
        );
        let batch = RelationshipMutationBatch::new(
            &ORDER_NAVIGATION,
            vec![
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: Some(RelationshipTrackedIdentity {
                            registration_id: 10,
                        }),
                        current: Some(RelationshipTrackedIdentity {
                            registration_id: 21,
                        }),
                    },
                ),
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: None,
                        current: Some(RelationshipTrackedIdentity {
                            registration_id: 22,
                        }),
                    },
                ),
                RelationshipMutationIdentityChange::Navigation(
                    RelationshipNavigationIdentityChange::Set {
                        previous: Some(RelationshipTrackedIdentity {
                            registration_id: 23,
                        }),
                        current: None,
                    },
                ),
            ],
        );

        let commands = relationship_commands_from_batch(&batch, &context).unwrap();

        assert_eq!(commands.len(), 3);
        assert_eq!(
            commands[0].kind,
            super::RelationshipCommandKind::Move {
                from_principal_registration_id: Some(10),
                to_principal_registration_id: 21,
                dependent_registration_id: 30
            }
        );
        assert_eq!(
            commands[0].relationship_values,
            vec![relation_value(SqlValue::I64(21))]
        );
        assert_eq!(
            commands[1].kind,
            super::RelationshipCommandKind::AttachNew {
                principal_registration_id: 22,
                dependent_registration_id: 30
            }
        );
        assert_eq!(
            commands[1].relationship_values,
            vec![relation_value(SqlValue::I64(22))]
        );
        assert_eq!(
            commands[2].kind,
            super::RelationshipCommandKind::Remove {
                principal_registration_id: 23,
                dependent_registration_id: 30,
                required: false,
            }
        );
    }

    #[test]
    fn relationship_batch_conversion_rejects_untracked_and_composite_relationships() {
        let context = RelationshipCommandBatchContext::for_principal(
            7,
            vec![relation_value(SqlValue::I64(7))],
            vec![relation_value(SqlValue::Null)],
            false,
        );
        let untracked_batch = RelationshipMutationBatch::new(
            &ORDER_ITEMS_NAVIGATION,
            vec![RelationshipMutationIdentityChange::Collection(
                RelationshipCollectionIdentityChange::Added(None),
            )],
        );
        let error = relationship_commands_from_batch(&untracked_batch, &context).unwrap_err();

        assert!(error.message().contains("requires a tracked"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);

        let composite_batch = RelationshipMutationBatch::new(
            &COMPOSITE_NAVIGATION,
            vec![RelationshipMutationIdentityChange::Collection(
                RelationshipCollectionIdentityChange::Added(Some(RelationshipTrackedIdentity {
                    registration_id: 11,
                })),
            )],
        );
        let error = relationship_commands_from_batch(&composite_batch, &context).unwrap_err();

        assert!(error.message().contains("simple foreign keys"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn relationship_batch_conversion_rejects_direct_many_to_many_relationships() {
        let context = RelationshipCommandBatchContext::for_principal(
            7,
            vec![relation_value(SqlValue::I64(7))],
            vec![relation_value(SqlValue::Null)],
            false,
        );
        let batch = RelationshipMutationBatch::new(
            &DIRECT_MANY_TO_MANY_NAVIGATION,
            vec![RelationshipMutationIdentityChange::Collection(
                RelationshipCollectionIdentityChange::Added(Some(RelationshipTrackedIdentity {
                    registration_id: 11,
                })),
            )],
        );

        let error = relationship_commands_from_batch(&batch, &context).unwrap_err();

        assert!(error.message().contains("direct many-to-many"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn dependent_relationship_batch_rejects_missing_principal_fk_values() {
        let context = RelationshipCommandBatchContext::for_dependent(
            30,
            Vec::new(),
            vec![relation_value(SqlValue::Null)],
            false,
        );
        let batch = RelationshipMutationBatch::new(
            &ORDER_NAVIGATION,
            vec![RelationshipMutationIdentityChange::Navigation(
                RelationshipNavigationIdentityChange::Set {
                    previous: None,
                    current: Some(RelationshipTrackedIdentity {
                        registration_id: 22,
                    }),
                },
            )],
        );

        let error = relationship_commands_from_batch(&batch, &context).unwrap_err();

        assert!(error.message().contains("without FK values"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn relationship_reconciliation_moves_unchanged_dependent_to_modified_update() {
        let registry = Arc::new(TrackingRegistry::default());
        let old_principal = tracked_loaded_dummy(&registry, 1);
        let new_principal = tracked_loaded_dummy(&registry, 2);
        let dependent = tracked_loaded_dummy(&registry, 10);

        let plan = registry
            .reconcile_relationship_commands(&[RelationshipCommand::move_dependent(
                old_principal.registration_id,
                new_principal
                    .registration_id
                    .expect("new principal registered"),
                dependent.registration_id.expect("dependent registered"),
                vec![relation_value(SqlValue::I64(2))],
            )])
            .unwrap();

        assert_eq!(dependent.state(), EntityState::Modified);
        assert_eq!(registry.registrations()[2].state, EntityState::Modified);
        assert_eq!(plan.operations().len(), 1);
        assert_eq!(
            plan.operations()[0].kind(),
            ReconciledRelationshipOperationKind::Update
        );
        assert_eq!(
            plan.operations()[0].relationship_values(),
            &[relation_value(SqlValue::I64(2))]
        );
    }

    #[test]
    fn relationship_reconciliation_rejects_required_removal_unless_dependent_deleted() {
        let registry = Arc::new(TrackingRegistry::default());
        let principal = tracked_loaded_dummy(&registry, 1);
        let mut dependent = tracked_loaded_dummy(&registry, 10);

        let error = registry
            .reconcile_relationship_commands(&[RelationshipCommand::remove_dependent(
                principal.registration_id.expect("principal registered"),
                dependent.registration_id.expect("dependent registered"),
                true,
                vec![relation_value(SqlValue::Null)],
            )])
            .unwrap_err();

        assert!(error.message().contains("required relationship"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
        assert_eq!(dependent.state(), EntityState::Unchanged);

        dependent.mark_deleted();
        let plan = registry
            .reconcile_relationship_commands(&[RelationshipCommand::remove_dependent(
                principal.registration_id.expect("principal registered"),
                dependent.registration_id.expect("dependent registered"),
                true,
                vec![relation_value(SqlValue::Null)],
            )])
            .unwrap();

        assert_eq!(plan.operations().len(), 1);
        assert_eq!(
            plan.operations()[0].kind(),
            ReconciledRelationshipOperationKind::Delete
        );
        assert_eq!(dependent.state(), EntityState::Deleted);
    }

    #[test]
    fn relationship_reconciliation_rejects_commands_targeting_deleted_principal_or_dependent() {
        let registry = Arc::new(TrackingRegistry::default());
        let mut principal = tracked_loaded_dummy(&registry, 1);
        let dependent = tracked_added_dummy(&registry);
        principal.mark_deleted();

        let principal_error = registry
            .reconcile_relationship_commands(&[RelationshipCommand::attach_new_dependent(
                principal.registration_id.expect("principal registered"),
                dependent.registration_id.expect("dependent registered"),
                vec![relation_value(SqlValue::I64(1))],
            )])
            .unwrap_err();

        assert!(
            principal_error
                .message()
                .contains("principal marked Deleted")
        );
        assert_eq!(principal_error.kind(), OrmErrorKind::Compile);

        principal.mark_unchanged();
        let mut deleted_dependent = tracked_loaded_dummy(&registry, 11);
        deleted_dependent.mark_deleted();
        let dependent_error = registry
            .reconcile_relationship_commands(&[RelationshipCommand::move_dependent(
                None,
                principal.registration_id.expect("principal registered"),
                deleted_dependent
                    .registration_id
                    .expect("dependent registered"),
                vec![relation_value(SqlValue::I64(1))],
            )])
            .unwrap_err();

        assert!(
            dependent_error
                .message()
                .contains("dependent marked Deleted")
        );
        assert_eq!(dependent_error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn relationship_reconciliation_rejects_conflicting_fk_values_for_one_dependent() {
        let registry = Arc::new(TrackingRegistry::default());
        let old_principal = tracked_loaded_dummy(&registry, 1);
        let new_principal = tracked_loaded_dummy(&registry, 2);
        let dependent = tracked_loaded_dummy(&registry, 10);

        let error = registry
            .reconcile_relationship_commands(&[
                RelationshipCommand::move_dependent(
                    old_principal.registration_id,
                    new_principal
                        .registration_id
                        .expect("new principal registered"),
                    dependent.registration_id.expect("dependent registered"),
                    vec![relation_value(SqlValue::I64(2))],
                ),
                RelationshipCommand::move_dependent(
                    old_principal.registration_id,
                    new_principal
                        .registration_id
                        .expect("new principal registered"),
                    dependent.registration_id.expect("dependent registered"),
                    vec![relation_value(SqlValue::I64(3))],
                ),
            ])
            .unwrap_err();

        assert!(error.message().contains("different values"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }

    #[test]
    fn save_changes_plan_orders_added_parents_before_children() {
        let plan = save_changes_operation_plan(&[
            &ORDER_ITEM_METADATA,
            &DUMMY_ENTITY_METADATA,
            &ORDER_METADATA,
        ])
        .unwrap();

        assert_eq!(plan.added_order(), &[1, 2, 0]);
        assert_eq!(plan.modified_order(), &[1, 2, 0]);
    }

    #[test]
    fn save_changes_plan_orders_deleted_children_before_parents() {
        let plan = save_changes_operation_plan(&[
            &ORDER_ITEM_METADATA,
            &DUMMY_ENTITY_METADATA,
            &ORDER_METADATA,
        ])
        .unwrap();

        assert_eq!(plan.deleted_order(), &[0, 2, 1]);
    }

    #[test]
    fn save_changes_plan_preserves_context_order_without_dependencies() {
        let plan = save_changes_operation_plan(&[&ORDER_METADATA, &DUMMY_ENTITY_METADATA]).unwrap();

        assert_eq!(plan.added_order(), &[0, 1]);
        assert_eq!(plan.modified_order(), &[0, 1]);
        assert_eq!(plan.deleted_order(), &[1, 0]);
    }

    #[test]
    fn save_changes_plan_ignores_foreign_keys_to_entities_outside_context() {
        let plan =
            save_changes_operation_plan(&[&ORDER_ITEM_METADATA, &DUMMY_ENTITY_METADATA]).unwrap();

        assert_eq!(plan.added_order(), &[0, 1]);
        assert_eq!(plan.modified_order(), &[0, 1]);
        assert_eq!(plan.deleted_order(), &[1, 0]);
    }

    #[test]
    fn save_changes_plan_ignores_simple_self_references() {
        let plan =
            save_changes_operation_plan(&[&CATEGORY_METADATA, &DUMMY_ENTITY_METADATA]).unwrap();

        assert_eq!(plan.added_order(), &[0, 1]);
        assert_eq!(plan.modified_order(), &[0, 1]);
        assert_eq!(plan.deleted_order(), &[1, 0]);
    }

    #[test]
    fn save_changes_plan_rejects_foreign_key_cycles() {
        let error =
            save_changes_operation_plan(&[&CYCLE_A_METADATA, &CYCLE_B_METADATA]).unwrap_err();

        assert!(error.message().contains("foreign-key cycle"));
        assert_eq!(error.kind(), OrmErrorKind::Compile);
    }
}
