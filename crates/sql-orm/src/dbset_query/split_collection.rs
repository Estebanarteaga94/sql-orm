mod graph;
pub use graph::{DbSetQueryIncludes, IncludeCardinality, IncludePath, Then};

use super::{
    DbSetQueryIncludeMany, PrefixedRow, apply_include_policy_filters,
    identity_mapped_navigation_value, metadata_column_expr, soft_delete_visibility_predicate_for,
    tenant_predicate_for,
};
use crate::{IncludeCollection, SoftDeleteEntity, TenantScopedEntity};
use sql_orm_core::{Entity, EntityMetadata, FromRow, NavigationMetadata, OrmError, Row, SqlValue};
use sql_orm_query::{
    ColumnRef, CompiledQuery, Expr, JoinType, Predicate, SelectProjection, SelectQuery,
};
use sql_orm_sqlserver::MAX_BOUND_VALUES;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Database PKs cannot be null or NaN. Normalize signed zero for hash equality.
#[derive(PartialEq)]
struct Key(SqlValue);

impl Key {
    fn new(value: SqlValue) -> Result<Self, OrmError> {
        if value.is_null() || matches!(value, SqlValue::F64(n) if n.is_nan()) {
            return Err(OrmError::mapping(
                "invalid primary key in split collection read",
            ));
        }
        Ok(Self(value))
    }
}

impl Eq for Key {}
impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        use SqlValue::*;
        std::mem::discriminant(&self.0).hash(state);
        match &self.0 {
            Bool(v) => v.hash(state),
            I32(v) => v.hash(state),
            I64(v) => v.hash(state),
            F64(v) => (if *v == 0.0 { 0 } else { v.to_bits() }).hash(state),
            String(v) => v.hash(state),
            Bytes(v) => v.hash(state),
            Uuid(v) => v.hash(state),
            Decimal(v) => v.hash(state),
            Date(v) => v.hash(state),
            Time(v) => v.hash(state),
            DateTime(v) => v.hash(state),
            DateTimeOffset(v) => v.hash(state),
            Null | TypedNull(_) => unreachable!("validated key"),
        }
    }
}

struct SplitRoots<E> {
    positions: HashMap<Key, usize>,
    keys: Vec<SqlValue>,
    entities: Vec<E>,
}
impl<E> SplitRoots<E> {
    fn new(rows: Vec<(Key, E)>) -> Self {
        let mut roots = Self {
            positions: HashMap::new(),
            keys: Vec::new(),
            entities: Vec::new(),
        };
        for (key, root) in rows {
            roots.insert(key, root);
        }
        roots
    }

    fn insert(&mut self, key: Key, root: E) -> usize {
        *self.positions.entry(key).or_insert_with_key(|key| {
            self.keys.push(key.0.clone());
            self.entities.push(root);
            self.entities.len() - 1
        })
    }
}

struct ChildPlan {
    navigation: &'static str,
    parent_key: &'static sql_orm_core::ColumnMetadata,
    nested: Vec<ChildPlan>,
    children: SelectQuery,
    child_pk: &'static str,
    key_expr: Expr,
    batch_size: usize,
}

impl ChildPlan {
    fn inspect(&self) -> Result<crate::BatchInspection, OrmError> {
        // prepare_relation validated all fixed operands. Render one bind slot through
        // the normal IN compiler; the actual identities are only known after loading.
        let mut compiled = sql_orm_sqlserver::SqlServerCompiler::compile_select(
            &self.child_batch(&[SqlValue::I32(0)]),
        )?;
        compiled.params.pop();
        let mut one_key = crate::InspectedStatement::from(compiled);
        one_key.parameter_types.push(Some(self.parent_key.sql_type));
        Ok(crate::BatchInspection {
            navigation: self.navigation,
            parent_key: self.parent_key.column_name,
            max_parent_keys: self.batch_size,
            one_key,
            children: self
                .nested
                .iter()
                .map(Self::inspect)
                .collect::<Result<_, _>>()?,
        })
    }

    fn child_batch(&self, keys: &[SqlValue]) -> SelectQuery {
        self.children
            .clone()
            .filter(Predicate::In(self.key_expr.clone(), keys.to_vec()))
    }
}

fn split_keys(
    root: &EntityMetadata,
    child: &EntityMetadata,
    nav: &NavigationMetadata,
) -> Result<(&'static str, &'static str), OrmError> {
    let ([root_pk], [child_pk], [_], [_]) = (
        root.primary_key.columns,
        child.primary_key.columns,
        nav.local_columns,
        nav.target_columns,
    ) else {
        return Err(OrmError::compile(
            "split collection loading requires single-column primary and relationship keys",
        ));
    };
    if child.column(child_pk).is_none() {
        return Err(OrmError::compile(
            "split collection child primary key is missing from column metadata",
        ));
    }
    Ok((root_pk, child_pk))
}

impl<E: Entity + SoftDeleteEntity + TenantScopedEntity> super::DbSetQuery<E> {
    fn apply_split_root_policies(&self, mut query: SelectQuery) -> Result<SelectQuery, OrmError> {
        let table = query.from;
        if let Some(p) = tenant_predicate_for::<E>(self.active_tenant.as_ref(), table)? {
            query = query.filter(p);
        }
        if let Some(p) = soft_delete_visibility_predicate_for::<E>(table, self.visibility)? {
            query = query.filter(p);
        }
        Ok(query)
    }

    fn prepare_roots(
        &self,
        root_query: SelectQuery,
        root_pk: &'static str,
        first: bool,
    ) -> Result<CompiledQuery, OrmError> {
        let root = E::metadata();
        let mut roots = self.apply_split_root_policies(root_query)?;
        let table = roots.from;
        roots.projection = root
            .columns
            .iter()
            .map(|c| {
                SelectProjection::expr_as(
                    Expr::Column(ColumnRef::new(table, c.rust_field, c.column_name)),
                    c.column_name,
                )
            })
            .collect();
        let key_expr = metadata_column_expr(root, table, root_pk)?;
        if first || roots.pagination.is_some() {
            for order in &roots.order_by {
                order.expr.try_for_each_column(&mut |column| {
                    if column.table == table {
                        Ok(())
                    } else {
                        Err(OrmError::compile(
                            "collection root windows require ordering by root columns",
                        ))
                    }
                })?;
            }
            if !roots
                .order_by
                .iter()
                .any(|order| matches!(&order.expr, Expr::Column(c) if c.column_name == root_pk))
            {
                roots.order_by.push(key_expr.clone().asc());
            }
            // Restrict the root set by membership, so extra matching join rows
            // cannot consume slots in TOP or OFFSET/FETCH.
            if !roots.joins.is_empty() {
                self.joined_types.validate_filters(
                    table,
                    &roots.joins,
                    roots.predicate.as_ref(),
                )?;
                let matching = sql_orm_query::Subquery {
                    body: sql_orm_query::ExistsQuery {
                        from: table,
                        joins: std::mem::take(&mut roots.joins),
                        predicate: roots.predicate.take(),
                    },
                    entity: root,
                };
                roots.predicate = Some(matching.contains(key_expr.clone(), key_expr.clone()));
            }
        }
        self.compile_rows(&roots, first)
    }

    fn prepare_relation<J: Entity + SoftDeleteEntity + TenantScopedEntity>(
        &self,
        navigation: &'static str,
        alias: &'static str,
        mut join: sql_orm_query::Join,
    ) -> Result<ChildPlan, OrmError> {
        let root = E::metadata();
        let child = J::metadata();
        let nav = root
            .navigation(navigation)
            .ok_or_else(|| OrmError::compile("split navigation missing"))?;
        let (root_pk, child_pk) = split_keys(root, child, nav)?;
        let table = self.select_query.from;
        let parent_key = root.column(root_pk).ok_or_else(|| {
            OrmError::compile("split parent primary key is missing from metadata")
        })?;
        let key_expr = metadata_column_expr(root, table, root_pk)?;
        // Return the parent's canonical PK alongside each child. SQL Server performs
        // the relationship comparison with the database's key types and collation.
        join.join_type = JoinType::Inner;
        let child_table = join.table;
        let mut children = SelectQuery::from_entity::<E>().join(join);
        children.from = table;
        children
            .projection
            .push(SelectProjection::expr_as(key_expr.clone(), "parent_key"));
        for column in child.columns {
            children.projection.push(SelectProjection::expr_as(
                Expr::Column(ColumnRef::new(
                    child_table,
                    column.rust_field,
                    column.column_name,
                )),
                format!("child__{}", column.column_name),
            ));
        }
        children = self.apply_split_root_policies(children)?;
        children = apply_include_policy_filters::<J>(children, self.active_tenant.as_ref(), alias)?;
        let base = self.joined_types.compile_select(&children)?;
        let batch_size = MAX_BOUND_VALUES - base.params.len();
        if batch_size == 0 {
            return Err(OrmError::compile(
                "split collection filters leave no parameter for parent keys",
            ));
        }
        Ok(ChildPlan {
            navigation,
            parent_key,
            nested: Vec::new(),
            children,
            child_pk,
            key_expr,
            batch_size,
        })
    }
}

impl<
    E: Entity + SoftDeleteEntity + TenantScopedEntity,
    J: Entity + SoftDeleteEntity + TenantScopedEntity,
> DbSetQueryIncludeMany<E, J>
{
    pub(super) async fn load_split(self, first: bool) -> Result<Vec<E>, OrmError>
    where
        E: FromRow + IncludeCollection<J>,
        J: FromRow + Clone,
    {
        self.into_graph().load(first).await
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, SplitRoots};
    use crate::prelude::*;
    use sql_orm_sqlserver::MAX_BOUND_VALUES;

    #[derive(Entity, Clone, Debug)]
    #[orm(table = "invoices", schema = "dbo")]
    struct Invoice {
        #[orm(primary_key)]
        id: i64,
        priority: i32,
        #[orm(has_many(Line,foreign_key=invoice_id))]
        lines: Collection<Line>,
    }
    #[derive(Entity, Clone, Debug)]
    #[orm(table = "lines", schema = "dbo")]
    struct Line {
        #[orm(primary_key)]
        id: i64,
        #[orm(foreign_key(entity=Invoice,column=id))]
        invoice_id: i64,
        #[orm(belongs_to(Invoice, foreign_key = invoice_id))]
        invoice: Navigation<Invoice>,
    }

    #[derive(TenantContext)]
    struct Tenant {
        tenant_id: i64,
    }

    #[derive(SoftDeleteFields)]
    #[allow(dead_code)]
    struct Deleted {
        #[orm(deleted_at)]
        #[orm(sql_type = "datetime2")]
        deleted_at: Option<String>,
    }

    #[derive(Entity, Clone, Debug)]
    #[orm(table = "parents", schema = "dbo", tenant = Tenant, soft_delete = Deleted)]
    struct Parent {
        #[orm(primary_key)]
        id: i64,
        #[orm(has_many(Child,foreign_key=parent_id))]
        children: Collection<Child>,
        #[orm(has_one(Child,foreign_key=parent_id))]
        featured: Navigation<Child>,
    }
    #[derive(Entity, Clone, Debug)]
    #[orm(table = "children", schema = "dbo", tenant = Tenant, soft_delete = Deleted)]
    struct Child {
        #[orm(primary_key)]
        id: i64,
        #[orm(foreign_key(entity=Parent,column=id))]
        parent_id: i64,
    }

    #[test]
    fn macro_matches_fluent_root_and_collection_plans() {
        let set = DbSet::<Invoice>::disconnected();
        let f = Invoice::fields();
        let __sql_orm_fields = 7_i64;
        let __sql_orm_base = 2;
        let mut calls = 0;
        let mut base = || {
            calls += 1;
            set.query().filter(f.priority.gt(0))
        };
        let key: DbSetQuery<Invoice> = query! {
            from i: Invoice in (base());
            where i.id == @__sql_orm_fields;
        };
        let fluent = set.query().filter(f.priority.gt(0)).filter(f.id.eq(7));
        assert_eq!(
            key.with(f.lines).prepare(true).unwrap().roots,
            fluent.with(f.lines).prepare(true).unwrap().roots
        );
        let mut bound = || {
            calls += 1;
            3
        };
        let page = query! {
            from i: Invoice in (set.query());
            where i.id in @{[7_i64, 8]} && !(i.priority < -1 || i.priority > @{bound()});
            include i.lines;
            order by i.priority desc, i.id asc;
            page @__sql_orm_base size @{bound() as u64};
        }
        .filter(f.id.ne(10));
        assert_eq!(calls, 3);
        let expected = set
            .query()
            .filter(
                f.id.is_in([7_i64, 8])
                    .and(f.priority.lt(-1).or(f.priority.gt(3)).not()),
            )
            .with(f.lines)
            .order_by(f.priority.desc())
            .order_by(f.id.asc())
            .paginate(PageRequest::new(2, 3))
            .filter(f.id.ne(10));
        let child = |graph: DbSetQueryIncludes<Invoice>| {
            let plan = graph.prepare(false).unwrap();
            assert_eq!(plan.children.len(), 1);
            let batch = plan.children[0].child_batch(&[SqlValue::I64(7)]);
            (
                plan.roots,
                graph.query.joined_types.compile_select(&batch).unwrap(),
            )
        };
        assert_eq!(child(page), child(expected));
    }

    #[test]
    fn macro_nested_exists_matches_fluent_parameters() {
        let set = DbSet::<Invoice>::disconnected();
        let i = Invoice::fields();
        let l = Line::fields();
        let generated = query! {
            from i: Invoice in (set.query());
            include i.lines.invoice;
            where i.id > 8;
            where exists i.lines.invoice as owner (owner.priority == 3);
            order by i.id asc;
            page 2 size 5;
        };
        let fluent = set
            .query()
            .with(i.lines.then(l.invoice))
            .filter(i.id.gt(8))
            .where_has_path(
                i.lines.then(l.invoice.aliased("owner")),
                i.priority.aliased("owner").eq(3),
            )
            .unwrap()
            .order_by(i.id.asc())
            .paginate(PageRequest::new(2, 5));
        assert_eq!(
            generated.prepare(false).unwrap().roots,
            fluent.prepare(false).unwrap().roots
        );
    }

    #[test]
    fn typed_nested_exists_binds_each_hop_and_rejects_conflicting_include_aliases() {
        let set = DbSet::<Invoice>::disconnected();
        let invoice = Invoice::fields();
        let line = Line::fields();
        let path = invoice.lines.then(line.invoice.aliased("owner"));
        let graph = set
            .query()
            .with(path)
            .where_has_path(path, invoice.priority.aliased("owner").gt(2))
            .unwrap();
        let plan = graph.prepare(true).unwrap();
        assert_eq!(plan.children.len(), 1);
        assert_eq!(plan.children[0].nested.len(), 1);
        insta::assert_snapshot!(
            "typed_nested_exists",
            format!("{}\n{:?}", plan.roots.sql, plan.roots.params)
        );
        let rejected = graph
            .with(invoice.lines.then(line.invoice.aliased("second")))
            .prepare(true)
            .err()
            .unwrap();
        assert!(rejected.message().contains("lines") && rejected.message().contains("invoice"));
    }

    #[test]
    fn typed_repeat_selects_the_original_path_and_keeps_cloned_filters_independent() {
        let set = DbSet::<Parent>::disconnected();
        let f = Parent::fields();
        let base = set
            .query()
            .with_active_tenant_for_test(crate::context::ActiveTenant {
                column_name: "tenant_id",
                value: SqlValue::I64(7),
            })
            .with(f.children)
            .with(f.featured);
        let filtered = base
            .clone()
            .with(f.children)
            .filter_included(Child::fields().id.aliased("children").gt(4));
        let plan = filtered.prepare(true).unwrap();
        let original = base.prepare(true).unwrap();
        assert_eq!(plan.roots, original.roots);
        assert_eq!(plan.children.len(), 2);
        let child_query = |plan: &super::ChildPlan| {
            sql_orm_sqlserver::ReadOperandTypes::for_entity::<Parent>()
                .compile_select(&plan.child_batch(&[SqlValue::I64(9)]))
                .unwrap()
        };
        assert_eq!(
            child_query(&plan.children[1]),
            child_query(&original.children[1])
        );
        assert!(
            !child_query(&original.children[0])
                .params
                .contains(&SqlValue::I64(4))
        );
        let child = child_query(&plan.children[0]);
        insta::assert_snapshot!(
            "typed_repeated_path_filtered_child",
            format!("{}\n{:?}", child.sql, child.params)
        );
    }

    #[test]
    fn inspect_aliased_graph_offline_includes_policies_and_parent_key_template() {
        let set = DbSet::<Parent>::disconnected();
        let query = set
            .query_with(sql_orm_query::SelectQuery::from_entity_as::<Parent>("p"))
            .with_active_tenant_for_test(crate::ActiveTenant {
                column_name: "tenant_id",
                value: SqlValue::I64(92837465),
            })
            .with(Parent::fields().children)
            .filter(Parent::fields().id.aliased("p").ne(81234567));
        let plan = query.inspect(QueryTerminal::First).unwrap();
        let preview = format!("{plan:#?}");
        assert!(!preview.contains("92837465"));
        assert!(!preview.contains("81234567"));
        insta::assert_snapshot!("offline_graph_inspection", preview);
        assert_ne!(
            query.inspect(QueryTerminal::All).unwrap().root.sql,
            plan.root.sql
        );
    }

    #[test]
    fn inspect_legacy_collection_follows_the_terminal_strategy() {
        let set = DbSet::<Invoice>::disconnected();
        let include = set
            .query()
            .include_many(Invoice::fields().lines)
            .unwrap()
            .join_strategy();
        assert!(
            include
                .inspect(QueryTerminal::All)
                .unwrap()
                .batches
                .is_empty()
        );
        assert_eq!(
            include.inspect(QueryTerminal::First).unwrap().batches.len(),
            1
        );
        let paged = include
            .order_by(Invoice::id.asc())
            .paginate(PageRequest::new(1, 2));
        assert_eq!(paged.inspect(QueryTerminal::All).unwrap().batches.len(), 1);
    }

    #[test]
    fn qry013_independent_plans_scope_aliases_policies_and_filters() {
        let set = DbSet::<Parent>::disconnected();
        let graph = set
            .query()
            .with_active_tenant_for_test(crate::context::ActiveTenant {
                column_name: "tenant_id",
                value: SqlValue::I64(7),
            })
            .include_many(Parent::fields().children)
            .unwrap()
            .filter_collection(Child::id.aliased("children").gt(4_i64))
            .include_one(Parent::fields().featured.aliased("one"))
            .unwrap();
        let plan = graph.prepare(true).unwrap();
        assert!(!plan.roots.sql.contains("JOIN"));
        assert_eq!(plan.roots.params, [SqlValue::I64(7)]);
        assert_eq!(plan.children.len(), 2);
        for (i, alias) in ["children", "one"].iter().enumerate() {
            let stmt = sql_orm_sqlserver::ReadOperandTypes::for_entity::<Parent>()
                .compile_select(&plan.children[i].child_batch(&[SqlValue::I64(1)]))
                .unwrap();
            assert_eq!(stmt.sql.matches("JOIN").count(), 1);
            assert!(
                stmt.sql
                    .contains(&format!("[{alias}].[deleted_at] IS NULL"))
            );
            assert!(stmt.sql.contains(&format!("[{alias}].[tenant_id] = @P")));
            assert_eq!(stmt.params.contains(&SqlValue::I64(4)), i == 0);
        }
        let duplicates = || set.query().include_many(Parent::fields().children).unwrap();
        assert!(
            duplicates()
                .include_many(Parent::fields().children.aliased("other"))
                .is_err()
        );
        assert!(
            duplicates()
                .include_one(Parent::fields().featured.aliased("CHILDREN"))
                .is_err()
        );
    }

    #[test]
    fn qry011_split_uses_root_alias_and_scopes_both_statements_to_the_tenant() {
        let set = DbSet::<Parent>::disconnected();
        let loader = set
            .query_with(sql_orm_query::SelectQuery::from_entity_as::<Parent>("p"))
            .with_active_tenant_for_test(crate::context::ActiveTenant {
                column_name: "tenant_id",
                value: SqlValue::I64(7),
            })
            .include_many(Parent::fields().children.aliased("c"))
            .unwrap()
            .split_query();
        let loader = loader.into_graph();
        let plan = loader.prepare(false).unwrap();
        assert_eq!(plan.roots.params, [SqlValue::I64(7)]);
        assert!(plan.roots.sql.contains("[p].[deleted_at] IS NULL"));
        assert!(plan.roots.sql.contains("[p].[tenant_id] = @P1"));
        let child = loader
            .query
            .joined_types
            .compile_select(&plan.children[0].child_batch(&[SqlValue::I64(9)]))
            .unwrap();
        assert!(child.sql.contains("[c].[deleted_at] IS NULL"));
        assert!(child.sql.contains("[p].[deleted_at] IS NULL"));
        assert!(child.sql.contains("[c].[tenant_id] = @P1"));
        assert!(child.sql.contains("[p].[tenant_id] = @P2"));
        assert_eq!(
            child.params,
            [SqlValue::I64(7), SqlValue::I64(7), SqlValue::I64(9)]
        );
        assert_eq!(plan.children[0].batch_size, MAX_BOUND_VALUES - 2);
    }
    #[test]
    fn qry011_rejects_composite_root_child_and_relationship_keys() {
        let root = *Invoice::metadata();
        let child = *Line::metadata();
        let nav = *root.navigation("lines").unwrap();
        let composite = sql_orm_core::PrimaryKeyMetadata::new(None, &["a", "b"]);
        let mut multi_root = root;
        multi_root.primary_key = composite;
        let mut multi_child = child;
        multi_child.primary_key = composite;
        let mut multi_fk = nav;
        multi_fk.target_columns = &["invoice_id", "tenant_id"];
        for (r, c, n) in [
            (multi_root, child, nav),
            (root, multi_child, nav),
            (root, child, multi_fk),
        ] {
            assert!(
                super::split_keys(&r, &c, &n)
                    .unwrap_err()
                    .message()
                    .contains("single-column")
            );
        }
    }

    #[test]
    fn qry011_batches_unique_keys_in_first_seen_order_and_skips_empty_roots() {
        let rows = [9, 2, 9, 1].map(|n| (Key::new(SqlValue::I64(n)).unwrap(), n));
        let roots = SplitRoots::<_>::new(Vec::from(rows));
        assert_eq!(
            roots.keys,
            [SqlValue::I64(9), SqlValue::I64(2), SqlValue::I64(1)]
        );
        assert_eq!(roots.entities, [9, 2, 1]);
        assert_eq!(roots.keys.chunks(2).count(), 2);
        let empty = SplitRoots::<Invoice>::new(Vec::new());
        assert_eq!(empty.keys.chunks(2).count(), 0);
    }

    #[test]
    fn qry011_plans_independent_root_and_filtered_child_statements() {
        let set = DbSet::<Invoice>::disconnected();
        let loader = set
            .query()
            .where_has(Invoice::fields().lines, Line::id.eq(11_i64))
            .unwrap()
            .include_many(Invoice::fields().lines.aliased("included"))
            .unwrap()
            .split_query()
            .filter_collection(Line::id.aliased("included").is_in([11_i64, 12]))
            .order_by(Invoice::id.desc());
        let loader = loader.into_graph();
        let plan = loader.prepare(false).unwrap();
        assert!(plan.roots.sql.contains("EXISTS ("));
        assert!(plan.roots.sql.ends_with("[id] DESC"));
        assert!(!plan.roots.sql.contains("[included]"));
        assert_eq!(plan.roots.params, [SqlValue::I64(11)]);
        assert_eq!(plan.children[0].batch_size, MAX_BOUND_VALUES - 2);
        let keys = vec![SqlValue::I64(1); plan.children[0].batch_size];
        let batch = loader
            .query
            .joined_types
            .compile_select(&plan.children[0].child_batch(&keys))
            .unwrap();
        assert!(batch.sql.contains("[included].[id] IN (@P1, @P2)"));
        assert!(batch.sql.contains("[dbo].[invoices].[id] IN (@P3,"));
        assert!(!batch.sql.contains("EXISTS"));
        assert_eq!(batch.params.len(), MAX_BOUND_VALUES);
        assert_eq!(&batch.params[..2], &[SqlValue::I64(11), SqlValue::I64(12)]);
        let invalid = set
            .query()
            .include_many(Invoice::fields().lines)
            .unwrap()
            .filter(Line::id.aliased("lines").eq(3_i64))
            .into_graph()
            .prepare(false);
        assert!(
            invalid
                .err()
                .unwrap()
                .message()
                .contains("outside the query scope")
        );
    }
    #[test]
    fn qry012_windows_apply_only_to_roots_and_preserve_join_cardinality() {
        let set = DbSet::<Invoice>::disconnected();
        let make = || {
            set.query()
                .try_left_join_navigation(Invoice::fields().lines.aliased("match_lines"))
                .unwrap()
                .where_has(Invoice::fields().lines, Line::id.eq(11_i64))
                .unwrap()
        };
        let loader = make()
            .include_many(Invoice::fields().lines)
            .unwrap()
            .order_by(Invoice::priority.desc())
            .paginate(PageRequest::new(2, 3));
        let loader = loader.into_graph();
        let page = loader.prepare(false).unwrap();
        assert!(
            page.roots
                .sql
                .contains(" IN (SELECT [dbo].[invoices].[id] FROM")
        );
        assert!(
            page.roots
                .sql
                .contains("LEFT JOIN [dbo].[lines] AS [match_lines]")
        );
        assert!(page.roots.sql.contains("EXISTS ("));
        assert!(page.roots.sql.ends_with("ORDER BY [dbo].[invoices].[priority] DESC, [dbo].[invoices].[id] ASC OFFSET @P2 ROWS FETCH NEXT @P3 ROWS ONLY"));
        assert_eq!(
            page.roots.params,
            [SqlValue::I64(11), SqlValue::I64(3), SqlValue::I64(3)]
        );
        let first = loader.prepare(true).unwrap();
        assert_eq!(
            first.roots.params,
            [SqlValue::I64(11), SqlValue::I64(3), SqlValue::I64(1)]
        );
        let children = loader
            .query
            .joined_types
            .compile_select(&first.children[0].child_batch(&[SqlValue::I64(7)]))
            .unwrap();
        assert!(
            !children.sql.contains("OFFSET")
                && !children.sql.contains("TOP")
                && !children.sql.contains("EXISTS")
        );
        assert_eq!(children.params, [SqlValue::I64(7)]);

        let before_include = make()
            .order_by(Invoice::priority.desc())
            .paginate(PageRequest::new(2, 3))
            .include_many(Invoice::fields().lines)
            .unwrap()
            .into_graph()
            .prepare(false)
            .unwrap();
        assert_eq!(before_include.roots, page.roots);
    }

    #[test]
    fn qry014_root_window_validates_nested_sources_and_appends_primary_key() {
        let set = DbSet::<Invoice>::disconnected();
        let loader = || {
            set.query()
                .include_many(Invoice::fields().lines)
                .unwrap()
                .into_graph()
        };
        let plan = loader()
            .order_by(Invoice::priority.times(Invoice::id).desc())
            .prepare(true)
            .unwrap();
        assert!(plan.roots.sql.ends_with("ORDER BY ([dbo].[invoices].[priority] * [dbo].[invoices].[id]) DESC, [dbo].[invoices].[id] ASC"));
        assert!(
            loader()
                .order_by(Invoice::priority.times(Line::id).desc())
                .prepare(true)
                .err()
                .unwrap()
                .message()
                .contains("ordering by root columns")
        );
    }

    #[test]
    fn qry012_first_defaults_to_primary_key_and_validates_window_before_io() {
        let set = DbSet::<Invoice>::disconnected();
        let loader = || set.query().include_many(Invoice::fields().lines).unwrap();
        let plan = loader().into_graph().prepare(true).unwrap();
        assert!(plan.roots.sql.starts_with("SELECT TOP (1)"));
        assert!(
            plan.roots
                .sql
                .ends_with("ORDER BY [dbo].[invoices].[id] ASC")
        );
        let ordered = loader()
            .order_by(Invoice::id.desc())
            .into_graph()
            .prepare(true)
            .unwrap();
        assert!(
            ordered
                .roots
                .sql
                .ends_with("ORDER BY [dbo].[invoices].[id] DESC")
        );
        assert!(
            loader()
                .take(0)
                .into_graph()
                .prepare(true)
                .err()
                .unwrap()
                .message()
                .contains("positive")
        );
        assert!(
            loader()
                .order_by(Line::id.aliased("lines").asc())
                .take(1)
                .into_graph()
                .prepare(false)
                .err()
                .unwrap()
                .message()
                .contains("ordering by root columns")
        );
    }
}
