use super::{
    ColumnMetadata, Entity, EntityColumn, EntityMapping, EntityMetadata, Field, IdentityMetadata,
    SqlTypeMapping, SqlValue,
};
use core::marker::PhantomData;

/// Infrastructure's fluent configuration for a domain model.
pub trait EntityConfiguration<Model> {
    fn configure(builder: &mut EntityBuilder<Model>);
}

/// Supplies the table identity expected by the existing query field representation.
pub struct MappingSource<M>(PhantomData<fn() -> M>);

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
    model: PhantomData<fn() -> Model>,
}

impl<Model> EntityBuilder<Model> {
    pub fn new(table: &'static str) -> Self {
        Self {
            table,
            schema: "dbo",
            properties: Vec::new(),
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
        field: MappedField<M, T>,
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
        field: MappedField<M, T>,
    ) -> PropertyBuilder<'_, T> {
        let builder = self.property(field);
        builder.property.column.primary_key = true;
        builder.property.column.updatable = false;
        builder
    }
}

pub struct PropertyBuilder<'a, T> {
    property: &'a mut ConfiguredProperty,
    marker: PhantomData<fn() -> T>,
}

impl<T: SqlTypeMapping> PropertyBuilder<'_, T> {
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
