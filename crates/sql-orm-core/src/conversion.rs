//! Conversions between a domain value and one SQL column.

use super::{OrmError, SqlTypeMapping};
use std::error::Error;

/// Infrastructure-owned conversion shared by multiple external maps.
pub trait ValueConverter {
    type Model;
    type Storage: SqlTypeMapping;
    type Error: Error + Send + Sync + 'static;

    fn encode(value: &Self::Model) -> Self::Storage;
    fn decode(value: Self::Storage) -> Result<Self::Model, Self::Error>;
}

/// Pairs both directions so the compiler checks that they agree on both types.
#[doc(hidden)]
pub struct Conversion<D, S, E> {
    encode: fn(&D) -> S,
    decode: fn(S) -> Result<D, E>,
}

impl<D, S, E: Error + Send + Sync + 'static> Conversion<D, S, E> {
    pub fn new(encode: fn(&D) -> S, decode: fn(S) -> Result<D, E>) -> Self {
        Self { encode, decode }
    }

    pub fn encode<V: ConversionShape<D, S>>(&self, value: &V) -> V::Storage {
        value.encode(self.encode)
    }

    pub fn decode<V: ConversionShape<D, S>>(
        &self,
        value: V::Storage,
        column: &str,
    ) -> Result<V, OrmError> {
        V::decode(value, self.decode).map_err(|error| {
            OrmError::mapping_with_source(
                format!("invalid value for mapped column `{column}`: {error}"),
                error,
            )
        })
    }
}

#[doc(hidden)]
pub trait ConversionShape<D, S>: Sized {
    type Storage;
    fn encode(&self, encode: fn(&D) -> S) -> Self::Storage;
    fn decode<E>(value: Self::Storage, decode: fn(S) -> Result<D, E>) -> Result<Self, E>;
}

impl<D, S> ConversionShape<D, S> for D {
    type Storage = S;
    fn encode(&self, encode: fn(&D) -> S) -> S {
        encode(self)
    }
    fn decode<E>(value: S, decode: fn(S) -> Result<D, E>) -> Result<Self, E> {
        decode(value)
    }
}

impl<D, S> ConversionShape<D, S> for Option<D> {
    type Storage = Option<S>;
    fn encode(&self, encode: fn(&D) -> S) -> Option<S> {
        self.as_ref().map(encode)
    }
    fn decode<E>(value: Option<S>, decode: fn(S) -> Result<D, E>) -> Result<Self, E> {
        value.map(decode).transpose()
    }
}

/// Used in concrete macro expansions to distinguish a domain operand from an
/// already accepted scalar operand. The inherent constant takes precedence
/// over the fallback when the two Rust types (including aliases) are equal.
#[doc(hidden)]
pub struct OperandTypes<D, S>(std::marker::PhantomData<fn(D) -> S>);
impl<D> OperandTypes<D, D> {
    pub const SAME: bool = true;
}
#[doc(hidden)]
pub trait DifferentOperandTypes {
    const SAME: bool = false;
}
impl<D, S> DifferentOperandTypes for OperandTypes<D, S> {}

#[doc(hidden)]
pub struct QueryEncoder<D, const SHARED: bool>(pub fn(&D) -> super::SqlValue);
impl<D, const SHARED: bool> Copy for QueryEncoder<D, SHARED> {}
impl<D, const SHARED: bool> Clone for QueryEncoder<D, SHARED> {
    fn clone(&self) -> Self {
        *self
    }
}
