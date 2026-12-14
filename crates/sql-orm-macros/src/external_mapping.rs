mod conversion;
mod relationship;
use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Error, Expr, ExprMethodCall, FnArg, GenericArgument, Ident, ImplItem, ItemImpl, Lit, LitStr,
    Pat, Path, PathArguments, Result, Stmt, Token, Type,
    parse::{Parse, ParseStream},
};

pub struct Arguments {
    model: Path,
    factory: Option<Path>,
    writable: bool,
}

impl Parse for Arguments {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let model = input.parse()?;
        let mut factory = None;
        let mut writable = false;
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "factory" if factory.is_none() => {
                    input.parse::<Token![=]>()?;
                    factory = Some(input.parse()?);
                }
                "writable" if !writable => writable = true,
                _ => {
                    return Err(Error::new(
                        key.span(),
                        "expected a single writable or factory = path option",
                    ));
                }
            }
        }
        Ok(Self {
            model,
            factory,
            writable,
        })
    }
}

struct Property {
    name: Ident,
    ty: Type,
    conversion: Option<conversion::Conversion>,
    column: LitStr,
    getter: Option<Path>,
    default: Option<TokenStream>,
    key: bool,
    rowversion: bool,
}

impl Property {
    fn decode(&self, value: TokenStream) -> TokenStream {
        match &self.conversion {
            Some(c) => c.decode(value, &self.column),
            None => value,
        }
    }
}

fn literal(call: &ExprMethodCall) -> Result<&Lit> {
    match call.args.first() {
        Some(Expr::Lit(value)) if call.args.len() == 1 => Ok(&value.lit),
        _ => Err(Error::new_spanned(call, "expected one literal argument")),
    }
}

fn string(call: &ExprMethodCall) -> Result<LitStr> {
    match literal(call)? {
        Lit::Str(value) if !value.value().is_empty() => Ok(value.clone()),
        _ => Err(Error::new_spanned(
            call,
            "expected a nonempty string literal",
        )),
    }
}

fn calls<'a>(expr: &'a Expr, builder: &Ident) -> Result<Vec<&'a ExprMethodCall>> {
    let mut chain = Vec::new();
    let mut receiver = expr;
    while let Expr::MethodCall(call) = receiver {
        if let Some(attr) = call.attrs.first() {
            return Err(Error::new_spanned(
                attr,
                "attributes on mapping statements are unsupported",
            ));
        }
        chain.push(call);
        receiver = &call.receiver;
    }
    if !matches!(receiver, Expr::Path(p) if p.path.is_ident(builder)) || chain.is_empty() {
        return Err(Error::new_spanned(
            expr,
            "expected a fluent call on the configuration builder",
        ));
    }
    chain.reverse();
    Ok(chain)
}

fn property(
    call: &ExprMethodCall,
    model_path: &Path,
    options: &[&ExprMethodCall],
) -> Result<Property> {
    let Some(Expr::Path(selector)) = call.args.first() else {
        return Err(Error::new_spanned(call, "expected Model::field"));
    };
    let segments = &selector.path.segments;
    if call.args.len() != 1
        || segments.len() != 2
        || segments[0].ident != model_path.segments.last().unwrap().ident
    {
        return Err(Error::new_spanned(selector, "expected Model::field"));
    }
    let name = segments[1].ident.clone();
    let explicit = match &call.turbofish {
        Some(args) => match args.args.first() {
            Some(GenericArgument::Type(ty)) if args.args.len() == 1 => Some(ty.clone()),
            _ => return Err(Error::new_spanned(args, "expected a single field type")),
        },
        None => None,
    };
    let getter = options
        .iter()
        .find(|call| call.method == "getter")
        .map(|call| match call.args.first() {
            Some(Expr::Path(path)) if call.args.len() == 1 => Ok(path.path.clone()),
            _ => Err(Error::new_spanned(call, "expected getter(path)")),
        })
        .transpose()?;
    let conversion = conversion::Conversion::parse(options, explicit.clone())?;
    let inference = quote!(::sql_orm::core::field_inference);
    let ty = match (&conversion, explicit) {
        (None, Some(ty)) => ty,
        _ => {
            let witness = if let Some(conversion) = &conversion {
                let encoded = conversion.encode(&name, getter.as_ref());
                quote!(#inference::getter::<#model_path, _>(|record| #encoded))
            } else if let Some(path) = &getter {
                quote!(#inference::getter::<#model_path, _>(#path))
            } else {
                quote!(#inference::field::<#model_path, _>(|record| &record.#name))
            };
            syn::parse_quote!(<#inference::Witness<{ #witness }> as #inference::Resolve>::Value)
        }
    };
    let column = LitStr::new(name.to_string().trim_start_matches("r#"), name.span());
    Ok(Property {
        name,
        ty,
        column,
        getter,
        conversion,
        default: None,
        rowversion: false,
        key: call.method == "has_key",
    })
}

fn configure_field(
    field: &mut Property,
    chain: &[&ExprMethodCall],
    mut expr: TokenStream,
) -> Result<TokenStream> {
    let mut seen = HashSet::new();
    for call in chain {
        let method = &call.method;
        if !seen.insert(method.to_string()) || call.turbofish.is_some() {
            return Err(Error::new_spanned(
                call,
                "duplicate or invalid property option",
            ));
        }
        let args = &call.args;
        match method.to_string().as_str() {
            "column_name" => field.column = string(call)?,
            "getter" | "has_conversion" | "has_converter" => {}
            "generated_on_insert" if args.len() == 1 => {
                expr = quote!(#expr.#method(#args));
            }
            "has_default" if args.len() == 1 && matches!(args.first(), Some(Expr::Path(_))) => {
                expr = quote!(#expr.set_default_expression(#args));
            }
            "has_default" => {
                let argument = args
                    .first()
                    .filter(|_| args.len() == 1)
                    .ok_or_else(|| Error::new_spanned(call, "expected one default value"))?;
                let parsed = super::default_literal::DefaultLiteral::parse(argument)?;
                let ty = &field.ty;
                let storage = quote!(<#ty as ::sql_orm::core::SqlTypeMapping>);
                let length = match chain
                    .iter()
                    .find(|option| option.method == "has_max_length")
                {
                    Some(option) => {
                        let n = literal(option)?;
                        quote!(Some(#n))
                    }
                    None => quote!(#storage::DEFAULT_MAX_LENGTH),
                };
                field.default = Some(parsed.checked_sql(
                    quote!(#storage::SQL_SERVER_TYPE),
                    length,
                    quote!(#storage::DEFAULT_PRECISION),
                    quote!(#storage::DEFAULT_SCALE),
                ));
                let value = parsed.value;
                expr = quote!(#expr.#method({
                    let value: <#ty as ::sql_orm::core::LiteralColumn>::Scalar = #value;
                    value.into()
                }));
            }
            "is_rowversion" if args.is_empty() => {
                field.rowversion = true;
                expr = quote!(#expr.#method());
            }
            "is_identity" if args.is_empty() => expr = quote!(#expr.#method()),
            "has_max_length" if matches!(literal(call)?, Lit::Int(_)) => {
                expr = quote!(#expr.#method(#args))
            }
            _ => {
                return Err(Error::new_spanned(
                    method,
                    "unsupported external property option",
                ));
            }
        }
    }
    if seen.contains("generated_on_insert")
        && ["has_default", "is_identity", "is_rowversion"]
            .iter()
            .any(|option| seen.contains(*option))
    {
        return Err(Error::new_spanned(
            &field.name,
            "generated_on_insert conflicts with another default, identity or rowversion",
        ));
    }
    if seen.contains("is_identity") && seen.contains("has_default") {
        return Err(Error::new_spanned(
            &field.name,
            "an identity column cannot have a default",
        ));
    }
    if field.rowversion
        && (field.key || seen.contains("has_max_length") || seen.contains("has_default"))
    {
        return Err(Error::new_spanned(
            &field.name,
            "a rowversion cannot be a mapped key or have a length or default",
        ));
    }
    Ok(expr)
}

pub fn expand(args: Arguments, mut item: ItemImpl) -> Result<TokenStream> {
    let model = args.model;
    let model_name = &model.segments.last().unwrap().ident;
    let Type::Path(map_ty) = &*item.self_ty else {
        return Err(Error::new_spanned(
            &item.self_ty,
            "expected a concrete mapping type",
        ));
    };
    let map = &map_ty.path;
    let map_ident = &map.segments.last().unwrap().ident;
    let expected_trait = item
        .trait_
        .as_ref()
        .and_then(|(_, path, _)| path.segments.last());
    if !item.generics.params.is_empty()
        || !matches!(expected_trait, Some(t) if t.ident == "EntityConfiguration" && matches!(&t.arguments, PathArguments::AngleBracketed(_)))
    {
        return Err(Error::new_spanned(
            &item.self_ty,
            "expected a concrete impl of EntityConfiguration<Model>",
        ));
    }
    let [ImplItem::Fn(config)] = item.items.as_mut_slice() else {
        return Err(Error::new_spanned(
            &item,
            "expected a single configure method",
        ));
    };
    let Some(FnArg::Typed(param)) = config.sig.inputs.first() else {
        return Err(Error::new_spanned(
            &config.sig,
            "expected a builder parameter",
        ));
    };
    let Pat::Ident(param) = &*param.pat else {
        return Err(Error::new_spanned(
            param,
            "expected a named builder parameter",
        ));
    };
    let builder = &param.ident;
    let map_name = map_ident.to_string();
    let fields_trait = format_ident!(
        "{}Fields",
        map_name.strip_suffix("Map").unwrap_or(&map_name)
    );
    let mut fields = Vec::new();
    let mut links = Vec::new();
    let mut table = LitStr::new(&model_name.to_string(), model_name.span());
    let mut schema = LitStr::new("dbo", model_name.span());
    let mut policies = std::collections::BTreeMap::new();
    let mut names = HashSet::new();
    let mut columns = HashSet::new();
    let original = std::mem::take(&mut config.block.stmts);
    for mut stmt in original {
        let Stmt::Expr(expr, _) = &mut stmt else {
            return Err(Error::new_spanned(
                stmt,
                "expected a fluent configuration statement",
            ));
        };
        let chain = calls(expr, builder)?;
        let first = chain[0];
        if first.method == "belongs_to" {
            links.push(relationship::Link::parse(&chain, model_name)?);
            continue;
        }
        if first.method != "property" && first.method != "has_key" {
            for call in chain {
                match call.method.to_string().as_str() {
                    "to_table" => table = string(call)?,
                    "has_schema" => schema = string(call)?,
                    "has_audit" | "has_soft_delete" | "has_tenant" => {
                        let policy = call
                            .turbofish
                            .as_ref()
                            .and_then(|args| match args.args.first() {
                                Some(GenericArgument::Type(ty))
                                    if args.args.len() == 1 && call.args.is_empty() =>
                                {
                                    Some(ty.clone())
                                }
                                _ => None,
                            })
                            .ok_or_else(|| {
                                Error::new_spanned(
                                    call,
                                    "expected a single policy type and no arguments",
                                )
                            })?;
                        if policies.insert(call.method.to_string(), policy).is_some() {
                            return Err(Error::new_spanned(call, "duplicate mapping policy"));
                        }
                    }
                    _ => {
                        return Err(Error::new_spanned(
                            &call.method,
                            "unsupported external mapping option",
                        ));
                    }
                }
            }
            config.block.stmts.push(stmt);
            continue;
        }
        let mut field = property(first, &model, &chain[1..])?;
        let name = &field.name;
        let method = &first.method;
        let base = quote!(#builder.#method(<#model as #fields_trait>::#name));
        let rewritten = configure_field(&mut field, &chain[1..], base)?;
        if !names.insert(field.name.to_string())
            || !columns.insert(field.column.value().to_lowercase())
        {
            return Err(Error::new_spanned(
                first,
                "duplicate mapped field or SQL column",
            ));
        }
        *expr = syn::parse2(rewritten)?;
        fields.push(field);
        config.block.stmts.push(stmt);
    }
    if !links.is_empty() {
        config.block.stmts.insert(
            0,
            syn::parse_quote!(#builder.set_relationships(Self::__SQL_ORM_RELATIONSHIPS);),
        );
    }
    if fields.is_empty() {
        return Err(Error::new_spanned(
            &config.sig,
            "expected at least one mapped field",
        ));
    }
    if fields.iter().filter(|f| f.rowversion).count() > 1 {
        return Err(Error::new_spanned(
            &config.sig,
            "only one rowversion is supported per table",
        ));
    }
    let policy_hook = |option: &str, hook: &str| {
        policies.get(option).map(|ty| {
            let hook = format_ident!("{hook}");
            quote!(fn #hook() -> Option<::sql_orm::core::EntityPolicyMetadata> {
                Some(<#ty as ::sql_orm::core::EntityPolicy>::metadata())
            })
        })
    };
    let audit = policy_hook("has_audit", "audit_policy");
    let tenant = policy_hook("has_tenant", "tenant_policy");
    let soft_delete = policy_hook("has_soft_delete", "soft_delete_policy");
    let tenant_bound = policies.get("has_tenant").map(|ty| {
        quote!(
            const _: &'static str = <#ty as ::sql_orm::TenantContext>::COLUMN_NAME;
        )
    });
    let policy_checks = (!policies.is_empty()).then(|| {
        let types = policies.values();
        let columns = fields.iter().map(|f| &f.column);
        quote! {
            const _: () = assert!(::sql_orm::core::mapping_columns_are_disjoint(&[
                &[#(#columns),*], #(<#types as ::sql_orm::core::EntityPolicy>::COLUMN_NAMES),*
            ]), "policy column collides with a mapped field or another policy");
        }
    });
    let added_edges = links
        .iter()
        .enumerate()
        .filter_map(|(i, link)| link.added_edge(map, i));
    let write_impl = args.writable.then(|| {
        let read = |field: &Property| {
            let name = &field.name;
            let ty = &field.ty;
            let value = if let Some(conversion) = &field.conversion {
                conversion.encode(name, field.getter.as_ref())
            } else if let Some(getter) = &field.getter {
                quote!(#getter(record))
            } else {
                quote!(::core::clone::Clone::clone(&record.#name))
            };
            quote!(<#ty as ::sql_orm::core::SqlTypeMapping>::to_sql_value(#value))
        };
        let values = fields.iter().map(|field| {
            let col = &field.column;
            let value = read(field);
            quote!(#col => Ok(#value))
        });
        let all = fields.iter().map(|field| {
            let col = &field.column;
            let value = read(field);
            quote!(::sql_orm::core::ColumnValue::new(#col, #value))
        });
        let references = links.iter().filter_map(relationship::Link::forward_field);
        let fk_setters = fields.iter()
            .filter(|f| f.getter.is_none() && links.iter().any(|link| link.foreign_key == f.name))
            .map(|f| {
                let (name, ty, col) = (&f.name, &f.ty, &f.column);
                let decoded = f.decode(quote!(<#ty as ::sql_orm::core::SqlTypeMapping>::from_sql_value(value.value.clone())?));
                quote!(#col => {
                    record.#name = #decoded;
                    Ok(())
                })
            });
        quote! {
            impl ::sql_orm::TrackingMapping for #map {
                fn retain_references(record: &mut Self::Model, source: Self::Model) {
                    #(record.#references = source.#references;)*
                }

                fn assign_fk(record: &mut Self::Model, value: &::sql_orm::core::ColumnValue) -> ::core::result::Result<(), ::sql_orm::core::OrmError> {
                    match value.column_name {
                        #(#fk_setters,)*
                        _ => Err(::sql_orm::core::OrmError::compile("foreign key requires a writable domain field")),
                    }
                }

                fn model_values(record: &Self::Model) -> ::std::vec::Vec<::sql_orm::core::ColumnValue> {
                    ::std::vec![#(#all),*]
                }
            }
            impl ::sql_orm::WritableMapping for #map {
                #audit
                fn column_value(record: &Self::Model, column: &'static str) -> ::core::result::Result<::sql_orm::core::SqlValue, ::sql_orm::core::OrmError> {
                    match column {
                        #(#values,)*
                        _ => Err(::sql_orm::core::OrmError::mapping(format!("unknown mapped column `{column}`"))),
                    }
                }
            }
        }
    });
    let payload_columns = fields.iter().map(|f| {
        let name = f.name.to_string();
        let field = name.trim_start_matches("r#");
        let column = &f.column;
        quote!((#field, #column))
    });
    let payload_bindings = fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.conversion.as_ref()?.payload_binding(map, i, &f.ty));
    let symbols = fields.iter().map(|f| {
        let (name, ty, col) = (&f.name, &f.ty, &f.column);
        let rust_name = LitStr::new(name.to_string().trim_start_matches("r#"), name.span());
        let column = quote!(&::sql_orm::core::EntityColumn::new(#rust_name, #col));
        if let Some((domain, encode)) = f.conversion.as_ref().and_then(conversion::Conversion::query_binding) {
            let conversion = quote!(::sql_orm::core::conversion);
            let binding = quote!(#conversion::QueryEncoder<#domain, {
                use #conversion::DifferentOperandTypes as _;
                #conversion::OperandTypes::<#domain, #ty>::SAME ||
                    #conversion::OperandTypes::<::core::option::Option<#domain>, #ty>::SAME
            }>);
            return quote! {
                const #name: ::sql_orm::core::Field<::sql_orm::core::MappingSource<#map>, #ty, #binding> =
                    ::sql_orm::MappedField::<#map, #ty>::new(#column).with_encoder(#encode);
            };
        }
        let init = if f.conversion.is_some() {
            quote!(::sql_orm::MappedField::new(#column))
        } else if let Some(getter) = &f.getter {
            quote!({ let _: fn(&#model) -> #ty = #getter; ::sql_orm::MappedField::new(#column) })
        } else {
            quote!(::sql_orm::MappedField::mapped(#column, |record| &record.#name))
        };
        quote!(const #name: ::sql_orm::MappedField<#map, #ty> = #init;)
    });
    let relationship::Links {
        checks,
        endpoints,
        declarations,
        selectors,
        forward_fields,
        forward_indices,
        indexes,
    } = relationship::Links::resolve(&links, &fields, &model, map, &table, &schema)?;
    let fk_indices = 0..declarations.len();
    let key_fields: Vec<_> = fields.iter().filter(|f| f.key).collect();
    let primary_target = if let [field] = key_fields.as_slice() {
        let ty = &field.ty;
        let col = &field.column;
        quote! {
            impl ::sql_orm::core::MappedPrimaryKey for #map {
                type Key = #ty;
                const MODEL_NAME: &'static str = stringify!(#model_name);
                const SCHEMA: &'static str = #schema;
                const TABLE: &'static str = #table;
                const KEY_COLUMN: &'static str = #col;
            }
        }
    } else {
        quote!()
    };
    let keys = fields.iter().filter(|f| f.key).map(|f| &f.column);
    let defaults = fields.iter().map(|f| match &f.default {
        Some(s) => quote!(Some(#s)),
        None => quote!(None),
    });
    let reads = fields.iter().map(|f| {
        let (ty, col) = (&f.ty, &f.column);
        let value = quote!(::sql_orm::core::Row::get_mapped::<#ty>(row, #col)?);
        f.decode(value)
    });
    let result = if let Some(factory) = args.factory {
        quote!(#factory(#(#reads),*))
    } else {
        let names = fields.iter().map(|f| &f.name);
        quote!(Ok(#model { #(#names: #reads,)* #(#forward_fields: None,)* }))
    };
    Ok(quote! {
           #item
           #(#payload_bindings)*
           #write_impl
           #primary_target
           #(#checks)*
           #(#endpoints)*
           #[allow(non_upper_case_globals)]
           impl #map {
               #(#selectors)*
               const __SQL_ORM_RELATIONSHIPS: &'static [::sql_orm::core::MappedRelationship] = &[#(#declarations),*];
           }
           #policy_checks
           #tenant_bound
           #[allow(non_upper_case_globals)]
           pub trait #fields_trait { #(#symbols)* }
           impl #fields_trait for #model {}
           impl ::sql_orm::MappingReadPolicies for #map { #soft_delete #tenant
    fn register_added_edges(graph:&mut ::sql_orm::AddedGraph){#(#added_edges)*} }
           impl ::sql_orm::EntityMapping for #map {
               type Model = #model;
               const PAYLOAD_COLUMNS: &'static [(&'static str, &'static str)] = &[#(#payload_columns),*];
               fn relationships() -> &'static [::sql_orm::core::MappedRelationship] {
                   Self::__SQL_ORM_RELATIONSHIPS
               }
               fn metadata() -> &'static ::sql_orm::EntityMetadata {
                   static META: ::std::sync::OnceLock<::sql_orm::EntityMetadata> = ::std::sync::OnceLock::new();
                   META.get_or_init(|| {
                       static COLUMNS: ::std::sync::OnceLock<::std::boxed::Box<[::sql_orm::core::ColumnMetadata]>> = ::std::sync::OnceLock::new();
                       let mut config = ::sql_orm::EntityBuilder::new(stringify!(#model_name));
                       <Self as ::sql_orm::EntityConfiguration<#model>>::configure(&mut config);
                       const DEFAULTS: &[Option<&str>] = &[#(#defaults),*];
                       let schema = config.schema();
                       let table = config.table();
                       let columns = COLUMNS.get_or_init(|| config.into_columns(DEFAULTS));
                       ::sql_orm::EntityMetadata { rust_name: stringify!(#model_name), table, schema,
                           renamed_from: None, columns, primary_key: ::sql_orm::core::PrimaryKeyMetadata::new(None, &[#(#keys),*]),
                           indexes: const { &[#(#indexes),*] },
                           foreign_keys: const { &[#(Self::__SQL_ORM_RELATIONSHIPS[#fk_indices].foreign_key),*] },
                           navigations: const { &[#(Self::__SQL_ORM_RELATIONSHIPS[#forward_indices].navigation.unwrap()),*] } }
                   })
               }
               fn from_row<R: ::sql_orm::core::Row>(row: &R) -> ::core::result::Result<Self::Model, ::sql_orm::core::OrmError> { #result }
           }
       })
}
