//! Type witnesses used by external mapping macros on stable Rust.
//!
//! A selector is an associated constant, so its signature needs a named type.
//! The accessor infers the Rust type without reading a model. A const projection
//! recovers that same type for the selector and foreign-key contracts.

use super::{DateTime, Decimal, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, Uuid};

pub struct Witness<const ID: u8>;
pub trait Resolve {
    type Value;
}

pub trait Scalar {
    const ID: u8;
}

pub const fn field<M, V: Scalar>(_: fn(&M) -> &V) -> u8 {
    V::ID
}

pub const fn getter<M, V: Scalar>(_: fn(&M) -> V) -> u8 {
    V::ID
}

macro_rules! scalars {
    ($($id:literal => $ty:ty),+ $(,)?) => {$(
        impl Scalar for $ty { const ID: u8 = $id; }
        impl Resolve for Witness<$id> { type Value = $ty; }
        impl Scalar for Option<$ty> { const ID: u8 = 128 + $id; }
        impl Resolve for Witness<{128 + $id}> { type Value = Option<$ty>; }
    )+};
}

scalars! {
    0 => bool, 1 => i32, 2 => i64, 3 => f64, 4 => String, 5 => Vec<u8>,
    6 => Uuid, 7 => Decimal, 8 => NaiveDate, 9 => NaiveTime,
    10 => NaiveDateTime, 11 => DateTime<FixedOffset>,
}
