//! Reconciles native navigations with the context unit of work.
use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};

use crate::core::{
    ColumnValue, Entity, EntityMetadata, NavigationKind, OrmError, SqlTypeMapping, SqlValue,
};
use crate::dbset_query::GraphKey;
use crate::tracking::{RegisteredTracked, principal_relationship_values};
use crate::{
    DbSet, EntityPersist, EntityPersistMode, EntityPrimaryKey, EntityState, RelationshipCommand,
    RelationshipMutationSource, Tracked, TrackingRegistryHandle,
};

#[doc(hidden)]
pub type RestoreCollection<E> = Box<dyn FnOnce(&mut E) + Send>;
type StageChildren = fn(
    &mut AddedGraph<'_>,
    usize,
    &[ColumnValue],
    &mut dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError>;

#[derive(Clone, Default, Debug)]
#[doc(hidden)]
pub struct LoadedPaths(pub(crate) HashMap<&'static str, LoadedPaths>);

impl LoadedPaths {
    pub fn get(&self, name: &str) -> Option<&Self> {
        self.0.get(name)
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

type UnlinkReference = fn(&mut AddedGraph, usize, ColumnValue, &dyn Any) -> Result<(), OrmError>;
struct GraphHandlers {
    add: StageChildren,
    edit: EditChildren,
    unlink: UnlinkReference,
}

type EditChildren = fn(
    &mut AddedGraph<'_>,
    usize,
    Option<&[ColumnValue]>,
    &LoadedPaths,
    &mut dyn Any,
    &dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError>;

#[doc(hidden)]
pub struct AddedGraph<'a> {
    registry: TrackingRegistryHandle,
    entities: &'a [&'static EntityMetadata],
    handlers: HashMap<TypeId, GraphHandlers>,
    connection: crate::SharedConnection,
    temporary: HashSet<usize>,
    handles: Vec<Box<dyn Any + Send + Sync>>,
    commands: Vec<RelationshipCommand>,
    roots: Vec<Box<dyn FnOnce() + Send>>,
}

impl<'a> AddedGraph<'a> {
    pub fn new(
        registry: TrackingRegistryHandle,
        entities: &'a [&'static EntityMetadata],
        connection: crate::SharedConnection,
    ) -> Self {
        Self {
            registry,
            connection,
            entities,
            handlers: HashMap::new(),
            temporary: HashSet::new(),
            handles: Vec::new(),
            commands: Vec::new(),
            roots: Vec::new(),
        }
    }

    pub fn register<E: Clone + RelationshipMutationSource + EntityPersist + EntityPrimaryKey>(
        &mut self,
        _: &DbSet<E>,
    ) {
        self.handlers.insert(
            TypeId::of::<E>(),
            GraphHandlers {
                add: stage_children::<E>,
                edit: edit_children::<E>,
                unlink: unlink_reference::<E>,
            },
        );
    }

    pub fn collect_roots<E: Clone + RelationshipMutationSource + EntityPersist>(
        &mut self,
        _: &DbSet<E>,
    ) -> Result<(), OrmError> {
        for entry in self.registry.tracked_for::<E>() {
            if self.temporary.contains(&entry.registration_id()) {
                continue;
            }
            if E::HAS_ADDED_COLLECTIONS && entry.state() == EntityState::Added {
                self.collect_root(entry)?;
            } else if entry.state() == EntityState::Modified {
                let paths = self.registry.loaded_paths(entry.registration_id());
                if !paths.is_empty() {
                    let mut current = entry.current_clone();
                    let mut original = entry.original_clone();
                    self.snapshot(&entry);
                    let changes = current.stage_loaded_edits(
                        &mut original,
                        &paths,
                        self,
                        entry.registration_id(),
                    )?;
                    if E::has_persisted_changes(&entry.current_clone(), &current) {
                        entry.replace_current_snapshot(current);
                    }
                    self.restore_root(entry, changes);
                }
            }
        }
        Ok(())
    }

    fn collect_root<E: Clone + RelationshipMutationSource>(
        &mut self,
        entry: RegisteredTracked<E>,
    ) -> Result<(), OrmError> {
        let changes = entry
            .current_clone()
            .stage_added_collections(self, entry.registration_id())?;
        self.restore_root(entry, changes);
        Ok(())
    }

    fn restore_root<E: Entity + Clone>(
        &mut self,
        entry: RegisteredTracked<E>,
        changes: Vec<RestoreCollection<E>>,
    ) {
        if !changes.is_empty() {
            let registry = self.registry.clone();
            self.roots.push(Box::new(move || {
                let Some(mut persisted) =
                    registry.current_snapshot_of::<E>(entry.registration_id())
                else {
                    return;
                };
                for restore in changes {
                    restore(&mut persisted);
                }
                entry.sync_persisted(persisted);
            }));
        }
    }

    pub fn collection<P: EntityPrimaryKey, C: Entity>(
        &mut self,
        parent: &mut P,
        id: usize,
        field: &'static str,
        access: fn(&mut P) -> &mut Vec<C>,
        writes: &mut Vec<RestoreCollection<P>>,
    ) -> Result<(), OrmError> {
        if access(parent).is_empty() {
            return Ok(());
        }
        let assignments = self.dependent_assignments(parent, id, field)?;
        let stage = self
            .handlers
            .get(&TypeId::of::<C>())
            .ok_or_else(|| OrmError::compile(format!("missing DbSet for collection {field}")))?;
        let restore = (stage.add)(self, id, &assignments, access(parent))?;
        writes.push(Box::new(move |persisted| restore(access(persisted))));
        Ok(())
    }

    fn snapshot<E: Entity + Clone>(&self, entry: &RegisteredTracked<E>) {
        self.connection.record_entry(entry, false);
    }

    pub fn edited_collection<P: EntityPrimaryKey, C: Entity>(
        &mut self,
        parent: &mut P,
        original: &mut P,
        id: usize,
        field: &'static str,
        paths: &LoadedPaths,
        access: fn(&mut P) -> &mut Vec<C>,
    ) -> Result<RestoreCollection<P>, OrmError> {
        let values = self.dependent_assignments(parent, id, field)?;
        let restore = self.edit_handler::<C>()?(
            self,
            id,
            Some(&values),
            paths,
            access(parent),
            access(original),
        )?;
        Ok(Box::new(move |entity| restore(access(entity))))
    }

    fn dependent_assignments<P: EntityPrimaryKey>(
        &self,
        parent: &P,
        id: usize,
        field: &'static str,
    ) -> Result<Vec<ColumnValue>, OrmError> {
        let nav = P::metadata().navigation(field).expect("derived navigation");
        let context =
            crate::context::principal_relationship_command_context(id, parent, nav, self.entities)?;
        Ok(principal_relationship_values(&context)?.1)
    }

    fn edit_handler<C: Entity>(&self) -> Result<EditChildren, OrmError> {
        self.handlers
            .get(&TypeId::of::<C>())
            .map(|handlers| handlers.edit)
            .ok_or_else(|| {
                OrmError::compile(format!("missing DbSet for {}", C::metadata().rust_name))
            })
    }

    pub fn edited_reference<P: EntityPrimaryKey, C: EntityPrimaryKey>(
        &mut self,
        parent: &mut P,
        original: &mut P,
        id: usize,
        field: &'static str,
        paths: &LoadedPaths,
        access: fn(&mut P) -> &mut Option<C>,
    ) -> Result<RestoreCollection<P>, OrmError> {
        let mut current: Vec<C> = access(parent).take().into_iter().collect();
        let prior: Vec<C> = access(original).take().into_iter().collect();
        let nav = P::metadata().navigation(field).expect("derived reference");
        let assignments = if nav.kind == NavigationKind::HasOne {
            let assignments = self.dependent_assignments(parent, id, field)?;
            if let Some(old) = prior.first() {
                if Some(old.primary_key_value()?)
                    != current.first().map(C::primary_key_value).transpose()?
                {
                    let unlink = self
                        .handlers
                        .get(&TypeId::of::<C>())
                        .ok_or_else(|| OrmError::compile("missing DbSet for inverse reference"))?
                        .unlink;
                    unlink(
                        self,
                        id,
                        ColumnValue::new(assignments[0].column_name, SqlValue::Null),
                        old,
                    )?;
                }
            }
            Some(assignments)
        } else {
            None
        };
        let restore = self.edit_handler::<C>()?(
            self,
            id,
            assignments.as_deref(),
            paths,
            &mut current,
            &prior,
        )?;
        Ok(Box::new(move |entity| {
            let mut values = Vec::<C>::new();
            restore(&mut values);
            *access(entity) = values.pop();
        }))
    }

    pub fn reference_fk<F: Clone + SqlTypeMapping, C: EntityPrimaryKey>(
        fk: &mut F,
        old_fk: &F,
        current: &mut Option<C>,
        original: &Option<C>,
    ) -> Result<(), OrmError> {
        let before = original.as_ref().map(C::primary_key_value).transpose()?;
        let after = current.as_ref().map(C::primary_key_value).transpose()?;
        let scalar = fk.clone().to_sql_value();
        if before == after {
            if scalar != old_fk.clone().to_sql_value() && after.as_ref() != Some(&scalar) {
                *current = None;
            }
        } else {
            let assigned = after.unwrap_or(SqlValue::Null);
            if scalar != old_fk.clone().to_sql_value()
                && scalar != assigned
                && !(scalar.is_null() && assigned.is_null())
            {
                return Err(OrmError::compile(
                    "navigation and foreign key assign different values",
                ));
            }
            *fk = F::from_sql_value(assigned)
                .map_err(|_| OrmError::compile("cannot clear a required foreign key"))?;
        }
        Ok(())
    }

    pub fn merge_field<F: Clone + SqlTypeMapping>(
        current: &mut F,
        previous: &F,
        canonical: F,
        column: &str,
    ) -> Result<(), OrmError> {
        let previous = previous.clone().to_sql_value();
        let current_value = current.clone().to_sql_value();
        let canonical_value = canonical.clone().to_sql_value();
        if current_value == previous {
            *current = canonical;
        } else if canonical_value != previous && canonical_value != current_value {
            return Err(OrmError::compile(format!(
                "conflicting edits to column {column} of the same tracked identity"
            )));
        }
        Ok(())
    }

    pub fn take_commands(&mut self) -> Vec<RelationshipCommand> {
        std::mem::take(&mut self.commands)
    }

    pub fn finish(mut self) {
        for restore in self.roots.drain(..) {
            restore();
        }
    }
}

fn stage_children<C: Clone + EntityPersist + RelationshipMutationSource>(
    graph: &mut AddedGraph<'_>,
    parent: usize,
    assignments: &[ColumnValue],
    values: &mut dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError> {
    let values = values
        .downcast_mut::<Vec<C>>()
        .expect("registered collection type");
    let children = values
        .drain(..)
        .map(|child| stage_new_child(graph, parent, assignments, child))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Box::new(move |target| {
        let target = target
            .downcast_mut::<Vec<C>>()
            .expect("registered collection type");
        *target = children.into_iter().map(|read| read()).collect();
    }))
}

fn stage_new_child<C: Clone + EntityPersist + RelationshipMutationSource>(
    graph: &mut AddedGraph<'_>,
    parent: usize,
    assignments: &[ColumnValue],
    child: C,
) -> Result<Box<dyn FnOnce() -> C + Send>, OrmError> {
    if matches!(child.persist_mode()?, EntityPersistMode::Update(_)) {
        return Err(OrmError::compile(format!(
            "new collection dependent {} already has a generated key",
            C::metadata().rust_name
        )));
    }
    let mut tracked = Tracked::from_added(child);
    tracked.attach_registry_added(graph.registry.clone());
    let id = tracked
        .relationship_registration_id()
        .expect("registered dependent");
    graph.temporary.insert(id);
    graph
        .commands
        .push(RelationshipCommand::attach_new_dependent(
            parent,
            id,
            assignments.to_vec(),
        ));
    let nested = if C::HAS_ADDED_COLLECTIONS {
        tracked
            .current()
            .clone()
            .stage_added_collections(graph, id)?
    } else {
        Vec::new()
    };
    Ok(Box::new(move || {
        let mut child = tracked.into_current();
        for restore in nested {
            restore(&mut child);
        }
        child
    }))
}

fn unlink_reference<C: EntityPrimaryKey + Clone + EntityPersist + RelationshipMutationSource>(
    graph: &mut AddedGraph<'_>,
    parent: usize,
    clear: ColumnValue,
    original: &dyn Any,
) -> Result<(), OrmError> {
    let original = original
        .downcast_ref::<C>()
        .expect("registered reference type");
    if graph
        .registry
        .registered_key::<C>(original.persisted_key()?)
        .is_some_and(|entry| entry.state() == EntityState::Deleted)
    {
        return Ok(());
    }
    let mut child = original.clone();
    child.bind_collection_fk(&clear)?;
    let _restore = edit_children::<C>(
        graph,
        parent,
        None,
        &LoadedPaths::default(),
        &mut vec![child],
        &vec![original.clone()],
    )?;
    Ok(())
}

fn edit_children<C: EntityPrimaryKey + Clone + EntityPersist + RelationshipMutationSource>(
    graph: &mut AddedGraph<'_>,
    parent: usize,
    assignments: Option<&[ColumnValue]>,
    paths: &LoadedPaths,
    values: &mut dyn Any,
    originals: &dyn Any,
) -> Result<RestoreCollection<dyn Any>, OrmError> {
    let current = values
        .downcast_mut::<Vec<C>>()
        .expect("registered collection type");
    let original = originals
        .downcast_ref::<Vec<C>>()
        .expect("registered collection type");
    let original_keys = original
        .iter()
        .map(|value| Ok((GraphKey::new(value.primary_key_value()?)?, value)))
        .collect::<Result<HashMap<_, _>, OrmError>>()?;
    let mut results: Vec<Box<dyn FnOnce() -> Option<C> + Send>> = Vec::new();
    let mut seen = HashSet::new();
    for mut child in current.drain(..) {
        let scalar = child.primary_key_value()?;
        let graph_key = GraphKey::new(scalar.clone())?;
        let previous = original_keys.get(&graph_key).copied();
        let Some(previous) = previous else {
            if let Some(assignments) = assignments {
                for field in assignments {
                    child.bind_collection_fk(field)?;
                }
                let restore = stage_new_child(graph, parent, assignments, child)?;
                results.push(Box::new(move || Some(restore())));
                continue;
            }
            if matches!(child.persist_mode()?, EntityPersistMode::Insert) {
                return Err(OrmError::compile(
                    "a replacement reference requires a persisted key",
                ));
            }
            results.push(Box::new(move || Some(child)));
            continue;
        };
        if !seen.insert(graph_key) {
            return Err(OrmError::compile(
                "duplicate dependent identity in loaded collection",
            ));
        }
        let key = crate::PersistedKey::from(scalar);

        let entry = match graph.registry.registered_key::<C>(key.clone()) {
            Some(entry) => entry,
            None => {
                let mut tracked = Tracked::from_loaded(previous.clone());
                tracked.attach_registry_loaded(graph.registry.clone(), key.clone())?;
                graph
                    .temporary
                    .insert(tracked.relationship_registration_id().unwrap());
                graph.handles.push(Box::new(tracked));
                graph.registry.registered_key::<C>(key).unwrap()
            }
        };
        if entry.state() == EntityState::Deleted {
            if C::has_persisted_changes(previous, &child) {
                return Err(OrmError::compile("cannot edit a dependent marked Deleted"));
            }
            continue;
        }
        let source = child.clone();
        let nested = child.stage_loaded_edits(
            &mut previous.clone(),
            paths,
            graph,
            entry.registration_id(),
        )?;
        let canonical = entry.current_clone();
        let wrapper_edits = child.relationship_change_batches();
        if C::has_persisted_changes(previous, &child) || !wrapper_edits.is_empty() {
            if entry.original_clone().concurrency_token()? != previous.concurrency_token()? {
                return Err(OrmError::concurrency_conflict());
            }
            child.merge_graph_edits(previous, canonical)?;
            if !graph.temporary.contains(&entry.registration_id()) {
                graph.snapshot(&entry);
            }
            entry.replace_current_snapshot(child);
            graph
                .registry
                .set_state(entry.registration_id(), EntityState::Modified);
        }
        let registry = graph.registry.clone();
        results.push(Box::new(move || {
            let mut persisted = registry.current_snapshot_of::<C>(entry.registration_id())?;
            persisted.retain_loaded_navigations(source);
            persisted.clear_relationship_changes();
            for restore in nested {
                restore(&mut persisted);
            }

            Some(persisted)
        }));
    }
    Ok(Box::new(move |target| {
        *target.downcast_mut::<Vec<C>>().unwrap() =
            results.into_iter().filter_map(|read| read()).collect();
    }))
}

impl Drop for AddedGraph<'_> {
    fn drop(&mut self) {
        // On failure the root still owns its pending graph (or receives it on rollback).
        // A retry must discover those children again from that root exactly once.
        for id in &self.temporary {
            self.registry.unregister(*id);
        }
    }
}
