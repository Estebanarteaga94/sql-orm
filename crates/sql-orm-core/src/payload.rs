//! Binding mapped scalar payloads at their derive site.
use super::{SqlTypeMapping, SqlValue};
use core::marker::PhantomData;

/// Select a converter by the Rust field or an explicitly named SQL column.
pub const fn column_index(columns: &[(&str, &str)], (name, physical): (&str, bool)) -> usize {
    let mut i = 0;
    while i < columns.len() {
        let (field, column) = columns[i];
        let candidate = if physical { column } else { field };
        if super::column_name_eq(candidate, name) {
            return i;
        }
        i += 1;
    }
    usize::MAX
}

/// Resolve declared payload members before invoking the infallible scalar
/// extraction contracts. Manual inputs are validated by the SQL compiler.
pub fn validate_fields(
    metadata: &super::EntityMetadata,
    fields: &[(&str, bool)],
) -> Result<(), super::OrmError> {
    for &(name, physical) in fields {
        let column = if physical {
            metadata.column(name)
        } else {
            metadata.field(name)
        };
        if column.is_none() {
            return Err(super::OrmError::compile(format!(
                "unknown input field or column `{name}` on `{}`",
                metadata.rust_name
            )));
        }
    }
    Ok(())
}

pub trait PayloadColumn<const I: usize, V> {
    fn encode(value: &V) -> SqlValue;
}

pub struct PayloadValue<'a, M, V, const I: usize>(&'a V, PhantomData<M>);
impl<'a, M, V, const I: usize> PayloadValue<'a, M, V, I> {
    pub fn new(value: &'a V) -> Self {
        Self(value, PhantomData)
    }
}

impl<M: PayloadColumn<I, V>, V, const I: usize> PayloadValue<'_, M, V, I> {
    pub fn bind(&self) -> SqlValue {
        M::encode(self.0)
    }
}

/// Method lookup uses the scalar fallback only when the map has no domain
/// encoder for this particular column and input type.
pub trait ScalarPayloadValue {
    fn bind(&self) -> SqlValue;
}
impl<M, V: SqlTypeMapping + Clone, const I: usize> ScalarPayloadValue
    for PayloadValue<'_, M, V, I>
{
    fn bind(&self) -> SqlValue {
        self.0.clone().to_sql_value()
    }
}
