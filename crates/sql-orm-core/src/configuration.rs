use super::{
    ColumnMetadata, Entity, EntityColumn, EntityMapping, EntityMetadata, Field, IdentityMetadata,
    SqlTypeMapping, SqlValue,
};
use core::marker::PhantomData;

/// SQL Server expressions that can supply a column value during an insert.
pub struct Sql;

/// A database default for a particular Rust storage type.
///
/// ```compile_fail
/// use sql_orm_core::Sql;
/// const INVALID: &str = Sql::utc_now.sql_for::<Option<String>>();
/// ```
pub struct SqlDefault<T>(DefaultExpression, PhantomData<fn() -> T>);

enum DefaultExpression {
    NewId,
    NewSequentialId,
    UtcDate,
    UtcTime,
    UtcNow,
    NowWithOffset,
}

mod default_target {
    pub trait Compatible<S> {}
    impl<S> Compatible<S> for S {}
    impl<S> Compatible<S> for Option<S> {}
}

/// Storage columns that accept the expression, including nullable columns.
pub trait DefaultTarget<S>: default_target::Compatible<S> {}
impl<S, T: default_target::Compatible<S>> DefaultTarget<S> for T {}

impl<T> SqlDefault<T> {
    pub const fn sql_for<Column: DefaultTarget<T>>(self) -> &'static str {
        self.as_sql()
    }

    pub const fn as_sql(self) -> &'static str {
        match self.0 {
            DefaultExpression::NewId => "NEWID()",
            DefaultExpression::NewSequentialId => "NEWSEQUENTIALID()",
            DefaultExpression::UtcDate => "CONVERT(date, SYSUTCDATETIME())",
            DefaultExpression::UtcTime => "CONVERT(time, SYSUTCDATETIME())",
            DefaultExpression::UtcNow => "SYSUTCDATETIME()",
            DefaultExpression::NowWithOffset => "SYSDATETIMEOFFSET()",
        }
    }
}

#[allow(non_upper_case_globals)]
impl Sql {
    /// Exact decimal constant for use in a mapped default.
    /// Mapping macros validate the argument against the column precision and scale.
    /// Panics when called directly with a value outside the Rust Decimal range.
    pub fn decimal(value: &str) -> rust_decimal::Decimal {
        rust_decimal::Decimal::from_str_exact(value).expect("invalid decimal default")
    }

    pub const new_id: SqlDefault<uuid::Uuid> = SqlDefault(DefaultExpression::NewId, PhantomData);
    pub const new_sequential_id: SqlDefault<uuid::Uuid> =
        SqlDefault(DefaultExpression::NewSequentialId, PhantomData);
    pub const utc_date: SqlDefault<chrono::NaiveDate> =
        SqlDefault(DefaultExpression::UtcDate, PhantomData);
    pub const utc_time: SqlDefault<chrono::NaiveTime> =
        SqlDefault(DefaultExpression::UtcTime, PhantomData);
    pub const now_with_offset: SqlDefault<chrono::DateTime<chrono::FixedOffset>> =
        SqlDefault(DefaultExpression::NowWithOffset, PhantomData);
    pub const utc_now: SqlDefault<chrono::NaiveDateTime> =
        SqlDefault(DefaultExpression::UtcNow, PhantomData);
}

/// Infrastructure's fluent configuration for a domain model.
pub trait EntityConfiguration<Model> {
    fn configure(builder: &mut EntityBuilder<Model>);
}

/// A mapped SQL source. During graph loading it holds the model produced by the map.
pub struct MappingSource<M: EntityMapping>(#[doc(hidden)] pub M::Model);

impl<M: EntityMapping> Clone for MappingSource<M>
where
    M::Model: Clone,
{
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

/// Decodes rows for graph assignment and returns the model at a graph terminal.
pub trait GraphEntity: QuerySource {
    fn read_graph_row<R: super::Row>(row: &R) -> Result<Self, super::OrmError>;
    fn into_model(self) -> QueryModel<Self>;
}

impl<E: Entity + super::FromRow> GraphEntity for E {
    fn read_graph_row<R: super::Row>(row: &R) -> Result<Self, super::OrmError> {
        E::from_row(row)
    }
    fn into_model(self) -> Self {
        self
    }
}
impl<M: EntityMapping> GraphEntity for MappingSource<M> {
    fn read_graph_row<R: super::Row>(row: &R) -> Result<Self, super::OrmError> {
        M::from_row(row).map(Self)
    }
    fn into_model(self) -> M::Model {
        self.0
    }
}

impl<M: EntityMapping> Entity for MappingSource<M> {
    fn metadata() -> &'static EntityMetadata {
        M::metadata()
    }
}

/// Connects a query's SQL source with the mapping used by full-row terminals.
pub trait QuerySource: Entity {
    type Mapping: EntityMapping;
}

impl<E: Entity + super::FromRow> QuerySource for E {
    type Mapping = super::DerivedMapping<E>;
}

impl<M: EntityMapping> QuerySource for MappingSource<M> {
    type Mapping = M;
}

pub type QueryModel<E> = <<E as QuerySource>::Mapping as EntityMapping>::Model;

pub type MappedField<M, T> = Field<MappingSource<M>, T>;

impl<M: EntityMapping, T> Field<MappingSource<M>, T> {
    /// The accessor checks the model's field type and visibility at the declaration site.
    pub const fn mapped(
        column: &'static EntityColumn<MappingSource<M>>,
        _accessor: fn(&M::Model) -> &T,
    ) -> Self {
        Self::new(column)
    }
}

/// Column options collected before the configuration is translated to static metadata.
pub struct ConfiguredProperty {
    pub column: ColumnMetadata,
    pub default_value: Option<SqlValue>,
}

pub struct EntityBuilder<Model> {
    table: &'static str,
    schema: &'static str,
    properties: Vec<ConfiguredProperty>,
    relationships: &'static [MappedRelationship],
    // Same metadata order as the entity derive: audit, soft delete, tenant.
    policies: [Option<super::EntityPolicyMetadata>; 3],
    model: PhantomData<fn() -> Model>,
}

impl<Model> EntityBuilder<Model> {
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            schema: "dbo",
            properties: Vec::new(),
            relationships: &[],
            policies: [None; 3],
            model: PhantomData,
        }
    }

    pub fn table(&self) -> &'static str {
        self.table
    }
    pub fn schema(&self) -> &'static str {
        self.schema
    }
    pub fn properties(&self) -> &[ConfiguredProperty] {
        &self.properties
    }

    pub fn relationships(&self) -> &'static [MappedRelationship] {
        self.relationships
    }

    #[doc(hidden)]
    pub fn set_relationships(&mut self, links: &'static [MappedRelationship]) {
        self.relationships = links;
    }

    pub fn has_audit<P: super::EntityPolicy>(&mut self) -> &mut Self {
        self.policies[0] = Some(P::metadata());
        self
    }

    pub fn has_soft_delete<P: super::EntityPolicy>(&mut self) -> &mut Self {
        self.policies[1] = Some(P::metadata());
        self
    }

    pub fn has_tenant<P: super::EntityPolicy>(&mut self) -> &mut Self {
        self.policies[2] = Some(P::metadata());
        self
    }

    #[doc(hidden)]
    pub fn into_columns(self, defaults: &[Option<&'static str>]) -> Box<[ColumnMetadata]> {
        assert_eq!(defaults.len(), self.properties.len());
        let mut columns: Vec<_> = self
            .properties
            .into_iter()
            .zip(defaults)
            .map(|(property, default)| ColumnMetadata {
                default_sql: default.or(property.column.default_sql),
                ..property.column
            })
            .collect();
        for policy in self.policies.into_iter().flatten() {
            for column in policy.columns {
                assert!(
                    !columns
                        .iter()
                        .any(|c| c.column_name.eq_ignore_ascii_case(column.column_name)),
                    "duplicate mapped policy column `{}`",
                    column.column_name
                );
                columns.push(*column);
            }
        }
        columns.into_boxed_slice()
    }

    pub fn to_table(&mut self, table: &'static str) -> &mut Self {
        self.table = table;
        self
    }

    pub fn has_schema(&mut self, schema: &'static str) -> &mut Self {
        self.schema = schema;
        self
    }

    pub fn property<M: EntityMapping<Model = Model>, T: SqlTypeMapping>(
        &mut self,
        field: Field<MappingSource<M>, T, impl Copy>,
    ) -> PropertyBuilder<'_, T> {
        let symbol = field.column();
        let index = self
            .properties
            .iter()
            .position(|p| p.column.rust_field == symbol.rust_field())
            .unwrap_or_else(|| {
                self.properties.push(ConfiguredProperty {
                    column: ColumnMetadata {
                        rust_field: symbol.rust_field(),
                        column_name: symbol.column_name(),
                        renamed_from: None,
                        sql_type: T::SQL_SERVER_TYPE,
                        nullable: T::NULLABLE,
                        primary_key: false,
                        identity: None,
                        default_sql: None,
                        computed_sql: None,
                        rowversion: false,
                        insertable: true,
                        updatable: true,
                        max_length: T::DEFAULT_MAX_LENGTH,
                        precision: T::DEFAULT_PRECISION,
                        scale: T::DEFAULT_SCALE,
                    },
                    default_value: None,
                });
                self.properties.len() - 1
            });
        PropertyBuilder {
            property: &mut self.properties[index],
            marker: PhantomData,
        }
    }

    pub fn has_key<M: EntityMapping<Model = Model>, T: SqlTypeMapping>(
        &mut self,
        field: Field<MappingSource<M>, T, impl Copy>,
    ) -> PropertyBuilder<'_, T> {
        let builder = self.property(field);
        builder.property.column.primary_key = true;
        builder.property.column.updatable = false;
        builder
    }
}

/// Scalar value accepted by a literal default on required and nullable storage.
#[doc(hidden)]
pub trait LiteralColumn: From<Self::Scalar> {
    type Scalar;
}

macro_rules! literal_columns {
    ($($ty:ty),+) => {$(
        impl LiteralColumn for $ty { type Scalar = $ty; }
        impl LiteralColumn for Option<$ty> { type Scalar = $ty; }
    )+};
}

literal_columns!(bool, i32, i64, f64, String, Vec<u8>, rust_decimal::Decimal);

pub struct PropertyBuilder<'a, T> {
    property: &'a mut ConfiguredProperty,
    marker: PhantomData<fn() -> T>,
}

impl<T: SqlTypeMapping> PropertyBuilder<'_, T> {
    /// Omit the column from inserts and use the database expression to generate it.
    pub fn generated_on_insert<S>(&mut self, expression: SqlDefault<S>) -> &mut Self
    where
        T: DefaultTarget<S>,
    {
        self.set_default_expression(expression);
        self.property.column.insertable = false;
        self
    }

    #[doc(hidden)]
    pub fn set_default_expression<S>(&mut self, expression: SqlDefault<S>) -> &mut Self
    where
        T: DefaultTarget<S>,
    {
        self.property.column.default_sql = Some(expression.sql_for::<T>());
        self
    }

    pub fn has_default(&mut self, value: T) -> &mut Self {
        self.property.default_value = Some(value.to_sql_value());
        self
    }
}

macro_rules! length_options {
    ($($ty:ty),+) => {$(
        impl PropertyBuilder<'_, $ty> {
            pub fn has_max_length(&mut self, length: u32) -> &mut Self {
                self.property.column.max_length = Some(length);
                self
            }
        }
    )+};
}

length_options!(String, Option<String>, Vec<u8>, Option<Vec<u8>>);

macro_rules! identity_options {
    ($($ty:ty),+) => {$(
        impl PropertyBuilder<'_, $ty> {
            pub fn is_identity(&mut self) -> &mut Self {
                self.property.column.identity = Some(IdentityMetadata::new(1, 1));
                self.property.column.insertable = false;
                self.property.column.updatable = false;
                self
            }
        }
    )+};
}

identity_options!(i32, i64);

impl PropertyBuilder<'_, Vec<u8>> {
    pub fn is_rowversion(&mut self) -> &mut Self {
        let column = &mut self.property.column;
        column.sql_type = super::SqlServerType::RowVersion;
        column.rowversion = true;
        column.insertable = false;
        column.updatable = false;
        column.max_length = None;
        self
    }
}

/// Checks SQL names declared by the mapping and its policies during macro expansion.
#[doc(hidden)]
pub const fn mapping_columns_are_disjoint(groups: &[&[&str]]) -> bool {
    let mut group = 0;
    while group < groups.len() {
        let mut index = 0;
        while index < groups[group].len() {
            let mut previous = 0;
            while previous < group {
                if super::column_name_in_list(groups[previous], groups[group][index], true) {
                    return false;
                }
                previous += 1;
            }
            index += 1;
        }
        group += 1;
    }
    true
}

/// Static target information allows cyclic links without recursively initializing maps.
pub trait MappedPrimaryKey: EntityMapping {
    const MODEL_NAME: &'static str;
    type Key: SqlTypeMapping;
    const SCHEMA: &'static str;
    const TABLE: &'static str;
    const KEY_COLUMN: &'static str;
}

/// Rust types accepted by a reference to a mapped scalar key.
#[doc(hidden)]
pub trait ReferencesKey<K> {}
impl<K> ReferencesKey<K> for K {}
impl<K> ReferencesKey<K> for Option<K> {}

#[doc(hidden)]
pub fn singular_value<T>(nav: &str, mut values: Vec<T>) -> Result<Option<T>, super::OrmError> {
    if values.len() > 1 {
        return Err(super::OrmError::mapping(format!(
            "multiple rows for singular navigation `{nav}`"
        )));
    }
    Ok(values.pop())
}

/// Permitted singular field shapes, including an indirection for recursive models.
#[doc(hidden)]
pub trait MappedSingular<T> {
    fn take_value(&mut self) -> Option<T>;
    fn assign(&mut self, value: Option<T>);
}
impl<T> MappedSingular<T> for Option<T> {
    fn take_value(&mut self) -> Option<T> {
        self.take()
    }
    fn assign(&mut self, value: Option<T>) {
        *self = value;
    }
}
impl<T> MappedSingular<T> for Option<Box<T>> {
    fn take_value(&mut self) -> Option<T> {
        self.take().map(|v| *v)
    }
    fn assign(&mut self, value: Option<T>) {
        *self = value.map(Box::new);
    }
}

/// Navigation endpoints are optional and belong to the same database constraint.
#[derive(Debug, Clone, Copy)]
pub struct MappedRelationship {
    pub foreign_key: super::ForeignKeyMetadata,
    pub navigation: Option<super::NavigationMetadata>,
    pub inverse: Option<super::NavigationMetadata>,
}

impl MappedRelationship {
    #[doc(hidden)]
    pub const fn new(
        fk: super::ForeignKeyMetadata,
        source: (&'static str, &'static str, &'static str),
        target_name: &'static str,
        navigation: Option<&'static str>,
        inverse: Option<(&'static str, super::NavigationKind)>,
    ) -> Self {
        use super::{NavigationKind, NavigationMetadata};
        Self {
            foreign_key: fk,
            navigation: match navigation {
                Some(name) => Some(NavigationMetadata::new(
                    name,
                    NavigationKind::BelongsTo,
                    target_name,
                    fk.referenced_schema,
                    fk.referenced_table,
                    fk.columns,
                    fk.referenced_columns,
                    Some(fk.name),
                )),
                None => None,
            },
            inverse: match inverse {
                Some((name, kind)) => Some(NavigationMetadata::new(
                    name,
                    kind,
                    source.0,
                    source.1,
                    source.2,
                    fk.referenced_columns,
                    fk.columns,
                    Some(fk.name),
                )),
                None => None,
            },
        }
    }
}
