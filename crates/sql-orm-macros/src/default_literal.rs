//! Compile a Rust literal once for both mapping styles. Keep the Rust value and
//! SQL spelling together so schema generation and property configuration agree.
use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Error, Expr, Lit, Result, UnOp};

pub struct DefaultLiteral {
    pub value: TokenStream,
    sql: String,
    compatible: TokenStream,
    span: proc_macro2::Span,
}

impl DefaultLiteral {
    pub fn parse(expr: &Expr) -> Result<Self> {
        if let Expr::Call(call) = expr {
            return Self::decimal(call);
        }
        let (operand, negative) = match expr {
            Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => (&*unary.expr, true),
            other => (other, false),
        };
        let Expr::Lit(literal) = operand else {
            return Err(Error::new_spanned(
                expr,
                "expected a scalar literal or a named SQL default",
            ));
        };
        let sign = if negative { "-" } else { "" };
        let (sql, value, compatible) = match &literal.lit {
            Lit::Bool(b) if !negative => (
                if b.value { "1" } else { "0" }.to_owned(),
                quote!(#expr),
                quote!(matches!(storage, SqlServerType::Bit)),
            ),
            Lit::Int(i) => {
                let sql = format!("{sign}{}", i.base10_digits());
                let n: i64 = sql.parse().map_err(|_| {
                    Error::new_spanned(expr, "integer default exceeds SQL Server bigint range")
                })?;
                let tiny = u8::try_from(n).is_ok();
                let small = i16::try_from(n).is_ok();
                let int = i32::try_from(n).is_ok();
                (
                    sql,
                    quote!(#expr),
                    quote!(match storage {
                        SqlServerType::TinyInt => #tiny,
                        SqlServerType::SmallInt => #small,
                        SqlServerType::Int => #int,
                        SqlServerType::BigInt => true,
                        _ => false,
                    }),
                )
            }
            Lit::Float(f) => {
                let digits = f.base10_digits();
                if !f.base10_parse::<f64>()?.is_finite() {
                    return Err(Error::new_spanned(expr, "float default must be finite"));
                }
                // Scientific notation makes SQL Server parse the constant as float.
                let exponent = if digits.contains(['e', 'E']) {
                    ""
                } else {
                    "E0"
                };
                (
                    format!("{sign}{digits}{exponent}"),
                    quote!(#expr),
                    quote!(matches!(storage, SqlServerType::Float)),
                )
            }
            Lit::Str(s) if !negative => {
                let units = s.value().encode_utf16().count();
                (
                    format!("N'{}'", s.value().replace('\'', "''")),
                    quote!(#expr.to_owned()),
                    quote!(
                        matches!(storage, SqlServerType::NVarChar) && match length { Some(n) => #units <= n as usize, None => true }
                    ),
                )
            }
            Lit::ByteStr(b) if !negative => {
                use std::fmt::Write;
                let bytes = b.value();
                let mut sql = String::from("0x");
                for byte in &bytes {
                    write!(sql, "{byte:02X}").unwrap();
                }
                let count = bytes.len();
                (
                    sql,
                    quote!(#expr.to_vec()),
                    quote!(
                        matches!(storage, SqlServerType::VarBinary) && match length { Some(n) => #count <= n as usize, None => true }
                    ),
                )
            }
            _ => return Err(Error::new_spanned(expr, "unsupported SQL default literal")),
        };
        Ok(Self {
            sql,
            value,
            compatible,
            span: expr.span(),
        })
    }

    fn decimal(call: &syn::ExprCall) -> Result<Self> {
        let Expr::Path(path) = &*call.func else {
            return Err(Error::new_spanned(
                call,
                "expected Sql::decimal with one decimal string",
            ));
        };
        let mut segments = path.path.segments.iter().rev();
        let is_decimal = segments.next().is_some_and(|s| s.ident == "decimal")
            && segments.next().is_some_and(|s| s.ident == "Sql");
        if !is_decimal || call.args.len() != 1 {
            return Err(Error::new_spanned(
                call,
                "expected Sql::decimal with one decimal string",
            ));
        }
        let Some(Expr::Lit(syn::ExprLit {
            lit: Lit::Str(lit), ..
        })) = call.args.first()
        else {
            return Err(Error::new_spanned(call, "expected a decimal string"));
        };
        let raw = lit.value();
        let unsigned = raw.strip_prefix('-').unwrap_or(&raw);
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if whole.is_empty()
            || raw.ends_with('.')
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err(Error::new_spanned(
                lit,
                "expected decimal digits with optional minus sign and fractional part",
            ));
        }
        let whole = whole.trim_start_matches('0');
        let fraction = fraction.trim_end_matches('0');
        let integral = whole.len();
        let fractional = fraction.len();
        let coefficient = format!("{whole}{fraction}")
            .trim_start_matches('0')
            .to_owned();
        let magnitude = if coefficient.is_empty() {
            Some(0)
        } else {
            coefficient.parse::<u128>().ok()
        };
        let Some(magnitude) = magnitude.filter(|n| *n < (1u128 << 96) && fractional <= 28) else {
            return Err(Error::new_spanned(
                lit,
                "default exceeds the range or scale of Rust Decimal",
            ));
        };
        let negative = raw.starts_with('-') && magnitude != 0;
        let sign = if negative { "-" } else { "" };
        let whole = if whole.is_empty() { "0" } else { whole };
        let mut sql = format!("{sign}{whole}");
        if !fraction.is_empty() {
            sql.push('.');
            sql.push_str(fraction);
        }
        let money_limit = i64::MAX as u128 + u128::from(negative);
        let money = fractional <= 4
            && magnitude * 10u128.pow(4u32.saturating_sub(fractional as u32)) <= money_limit;
        let compatible = quote!(match storage {
            SqlServerType::Decimal => match (precision, scale) {
                (Some(p), Some(s)) => p > 0 && p <= 38 && s <= p && #integral <= (p - s) as usize && #fractional <= s as usize,
                _ => false,
            },
            SqlServerType::Money => #money,
            _ => false,
        });
        // Use the checked, normalized spelling for both the SQL and Rust value.
        Ok(Self {
            span: lit.span(),
            value: quote!(#path(#sql)),
            sql,
            compatible,
        })
    }

    pub fn checked_sql(
        &self,
        storage: TokenStream,
        length: TokenStream,
        precision: TokenStream,
        scale: TokenStream,
    ) -> TokenStream {
        let Self {
            sql, compatible, ..
        } = self;
        let check = quote_spanned!(self.span=> assert!(#compatible, "default literal is incompatible with the SQL column type, range or length"));
        quote!(const {
            use ::sql_orm::core::SqlServerType;
            let storage = #storage;
            let length: Option<u32> = #length;
            let precision: Option<u8> = #precision;
            let scale: Option<u8> = #scale;
            #check;
            #sql
        })
    }
}
