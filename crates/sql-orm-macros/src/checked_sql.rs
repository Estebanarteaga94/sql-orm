use proc_macro2::TokenStream;
use quote::quote;
use sql_orm_sqlserver::static_sql::{Catalog, Diagnostic};
use std::{env, fs, path::PathBuf};
use syn::{
    Error, Expr, LitStr, Result, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};
use unicode_width::UnicodeWidthStr;

pub(super) struct Input {
    context: Expr,
    row: Type,
    snapshot: Option<LitStr>,
    sql: LitStr,
    args: Punctuated<Expr, Token![,]>,
}

mod kw {
    syn::custom_keyword!(snapshot);
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let context = input.parse()?;
        input.parse::<Token![,]>()?;
        let row = input.parse()?;
        input.parse::<Token![,]>()?;
        let snapshot = if input.peek(kw::snapshot) {
            input.parse::<kw::snapshot>()?;
            input.parse::<Token![=]>()?;
            let path = input.parse()?;
            input.parse::<Token![,]>()?;
            Some(path)
        } else {
            None
        };
        let sql = input.parse::<LitStr>()?;
        let args = if input.is_empty() {
            Punctuated::new()
        } else {
            input.parse::<Token![,]>()?;
            input.parse_terminated(Expr::parse, Token![,])?
        };
        Ok(Self {
            context,
            row,
            snapshot,
            sql,
            args,
        })
    }
}

pub(super) fn expand(input: Input) -> Result<TokenStream> {
    let Input {
        context,
        row,
        snapshot,
        sql,
        args,
    } = input;
    let span = snapshot.as_ref().unwrap_or(&sql).span();
    let configured = snapshot
        .map(|p| p.value())
        .or_else(|| env::var("SQL_ORM_SNAPSHOT").ok())
        .unwrap_or_else(|| "model_snapshot.json".to_owned());
    let manifest = env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| Error::new(span, "missing CARGO_MANIFEST_DIR"))?;
    let path = PathBuf::from(manifest).join(&configured);
    let json = fs::read_to_string(&path).map_err(|e| {
        Error::new(
            span,
            format!("unable to read SQL snapshot '{configured}': {e}"),
        )
    })?;
    let catalog = Catalog::from_json(&json)
        .map_err(|e| Error::new(span, format!("invalid SQL snapshot '{configured}': {e}")))?;
    let text = sql.value();
    catalog
        .check(&text, args.len(), "dbo")
        .map_err(|error| Error::new(sql.span(), diagnostic(&text, &error)))?;
    let path = path
        .to_str()
        .ok_or_else(|| Error::new(span, "snapshot path must be UTF-8"))?;
    let args = args.iter();
    Ok(quote! {{
        use ::sql_orm::DbContext as _;
        // Track the catalog and its configuration in rustc's dependency information.
        const _: &[u8] = include_bytes!(#path);
        const _: ::core::option::Option<&str> = option_env!("SQL_ORM_SNAPSHOT");
        (#context).raw::<#row>(#sql) #(.param(#args))*
    }})
}

fn diagnostic(sql: &str, error: &Diagnostic) -> String {
    let start = error.range.start;
    let before = &sql[..start];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line_end = sql[start..].find('\n').map_or(sql.len(), |i| start + i);
    let excerpt = sql[line_start..line_end].trim_end_matches('\r');
    let prefix = &sql[line_start..start];
    let column = prefix.chars().count() + 1;
    // Count SQL columns in characters, but place the indicator in display cells.
    let indent = prefix
        .split('\t')
        .map(|part| " ".repeat(part.width()))
        .collect::<Vec<_>>()
        .join("\t");
    let width = sql[start..error.range.end.min(line_end)].width().max(1);
    format!(
        "SQL {:?} at line {line}, column {column} [sql-orm:{}..{}]: {}\n{excerpt}\n{indent}{}",
        error.kind,
        start,
        error.range.end,
        error.message,
        "^".repeat(width)
    )
}
