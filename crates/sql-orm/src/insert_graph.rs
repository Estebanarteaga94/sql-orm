//! Typed write plan for insert inputs that declare dependent collections.
use crate::context::{fetch_inserted, merge_relationship_values, principal_foreign_key};
use crate::core::{ColumnValue, Entity, FromRow, Insertable, OrmError, Relation, ToMany};
use crate::{
    AuditEntity, DbSet, EntityPrimaryKey, IncludeCollection, SharedConnection, TenantScopedEntity,
};
use sql_orm_query::CompiledQuery;
use sql_orm_tiberius::{MssqlConnection, TokioConnectionStream};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

type Connection = MssqlConnection<TokioConnectionStream>;
type WriteFuture<'a> = Pin<Box<dyn Future<Output = Result<(), OrmError>> + Send + 'a>>;

/// An input accepted by `DbSet::insert`. Flat `Insertable` models implement this
/// automatically. The derive builds a typed plan for inputs with mapped collections.
pub trait InsertInput<E: Entity> {
    #[doc(hidden)]
    fn into_insert_plan(self) -> InsertPlan<E>;
}

// Existing manual and derived Insertable implementations keep the single-row path.
impl<E: Entity, I: Insertable<E>> InsertInput<E> for I {
    fn into_insert_plan(self) -> InsertPlan<E> {
        InsertPlan::new(self.values())
    }
}

#[doc(hidden)]
pub struct InsertPlan<E: Entity> {
    values: Vec<ColumnValue>,
    collections: Vec<(&'static str, Box<dyn DependentCollection<E>>)>,
}

trait DependentCollection<E>: Send {
    fn write<'a>(
        self: Box<Self>,
        parent: &'a mut E,
        shared: &'a SharedConnection,
        connection: &'a mut Connection,
    ) -> WriteFuture<'a>;
}

struct Children<E: Entity, C: Entity> {
    relation: Relation<E, C, ToMany>,
    rows: Vec<InsertPlan<C>>,
}

impl<E: EntityPrimaryKey + IncludeCollection<C>, C: AuditEntity + FromRow + TenantScopedEntity>
    DependentCollection<E> for Children<E, C>
{
    fn write<'a>(
        self: Box<Self>,
        parent: &'a mut E,
        shared: &'a SharedConnection,
        connection: &'a mut Connection,
    ) -> WriteFuture<'a> {
        Box::pin(async move {
            let nav = E::metadata()
                .navigation(self.relation.name())
                .ok_or_else(|| {
                    OrmError::compile(format!("unknown collection `{}`", self.relation.name()))
                })?;
            let (fk, _) = principal_foreign_key(parent, nav, C::metadata())?;
            let set = DbSet::<C>::new(shared.clone());
            let mut saved = Vec::with_capacity(self.rows.len());
            for mut row in self.rows {
                row.values = merge_relationship_values(row.values, std::slice::from_ref(&fk))?;
                saved.push(row.write(&set, shared, connection).await?);
            }
            parent.set_included_collection(nav.rust_field, saved)
        })
    }
}

impl<E: Entity> InsertPlan<E> {
    pub fn new(values: Vec<ColumnValue>) -> Self {
        Self {
            values,
            collections: Vec::new(),
        }
    }

    pub fn collection<C, I>(&mut self, relation: Relation<E, C, ToMany>, inputs: Vec<I>)
    where
        E: EntityPrimaryKey + IncludeCollection<C>,
        C: AuditEntity + FromRow + TenantScopedEntity,
        I: InsertInput<C>,
    {
        self.collections.push((
            relation.name(),
            Box::new(Children {
                relation,
                rows: inputs
                    .into_iter()
                    .map(InsertInput::into_insert_plan)
                    .collect(),
            }),
        ));
    }
}

impl<E: AuditEntity + FromRow + TenantScopedEntity> InsertPlan<E> {
    async fn write(
        self,
        set: &DbSet<E>,
        shared: &SharedConnection,
        connection: &mut Connection,
    ) -> Result<E, OrmError> {
        let mut names = std::collections::HashSet::new();
        for (name, _) in &self.collections {
            if !names.insert(*name) {
                return Err(OrmError::compile(format!(
                    "insert maps collection `{name}` more than once"
                )));
            }
        }
        let mut parent =
            fetch_inserted(connection, set.compile_insert_values(self.values)?).await?;
        for (_, children) in self.collections {
            children.write(&mut parent, shared, connection).await?;
        }
        Ok(parent)
    }

    pub(crate) async fn execute(self, set: &DbSet<E>) -> Result<E, OrmError> {
        if self.collections.is_empty() {
            return set.insert_entity_values(self.values).await;
        }
        let shared = set.require_connection()?;
        if shared.is_transaction_active() {
            // Hold the pinned connection across the savepoint and every dependent write.
            // A caller may handle this insert's error and still commit unrelated work.
            static NEXT_SAVEPOINT: AtomicU64 = AtomicU64::new(1);
            let savepoint = format!(
                "orm_graph_{:016x}",
                NEXT_SAVEPOINT.fetch_add(1, Ordering::Relaxed)
            );
            let mut connection = shared.lock().await?;
            connection
                .execute(CompiledQuery::new(
                    format!("SAVE TRANSACTION {savepoint}"),
                    vec![],
                ))
                .await?;
            let result = self.write(set, &shared, &mut connection).await;
            if result.is_err() {
                connection
                    .execute(CompiledQuery::new(
                        format!("IF XACT_STATE() = 1 ROLLBACK TRANSACTION {savepoint}"),
                        vec![],
                    ))
                    .await?;
            }
            result
        } else {
            shared
                .run_transaction(|tx| async move {
                    let mut connection = tx.lock().await?;
                    self.write(set, &tx, &mut connection).await
                })
                .await
        }
    }
}
