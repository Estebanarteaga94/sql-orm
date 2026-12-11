use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::{Block, Expr, Ident, Lit, Path, Result, Token, TypePath, parenthesized};

mod shapes;

mod kw {
    syn::custom_keyword!(exists);
    syn::custom_keyword!(left);
    syn::custom_keyword!(inner);
    syn::custom_keyword!(join);
    syn::custom_keyword!(select);
    syn::custom_keyword!(distinct);
    syn::custom_keyword!(group);
    syn::custom_keyword!(having);

    syn::custom_keyword!(from);
    syn::custom_keyword!(include);
    syn::custom_keyword!(order);
    syn::custom_keyword!(by);
    syn::custom_keyword!(asc);
    syn::custom_keyword!(desc);
    syn::custom_keyword!(page);
    syn::custom_keyword!(size);
    syn::custom_keyword!(take);
    syn::custom_keyword!(is);
    syn::custom_keyword!(not);
    syn::custom_keyword!(null);
}

pub(super) struct Query {
    orm: Path,
    model: TypePath,
    source: Expr,
    binding: Ident,
    fields: Ident,
    steps: Vec<TokenStream>,
    setup: Vec<TokenStream>,
    aliases: std::collections::BTreeMap<String, Ident>,
    graph: bool,
    grouped: bool,
    selected: bool,
    composed: bool,
}

impl Parse for Query {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        // The public wrapper supplies $crate, including when Cargo renamed the dependency.
        let orm = input.parse()?;
        input.parse::<Token![;]>()?;
        input.parse::<kw::from>()?;
        let binding = input.parse()?;
        input.parse::<Token![:]>()?;
        let model = input.parse()?;
        input.parse::<Token![in]>()?;
        let source;
        parenthesized!(source in input);
        let source_expr = source.parse()?;
        if !source.is_empty() {
            return Err(source.error("expected one Rust query builder expression"));
        }
        input.parse::<Token![;]>()?;
        let mut query = Self {
            orm,
            model,
            source: source_expr,
            binding,
            fields: Ident::new("__sql_orm_fields", Span::mixed_site()),
            steps: Vec::new(),
            setup: Vec::new(),
            aliases: Default::default(),
            graph: false,
            grouped: false,
            selected: false,
            composed: false,
        };
        let mut window = false;
        while !input.is_empty() {
            if input.peek(Token![where]) {
                input.parse::<Token![where]>()?;
                if input.peek(kw::exists) {
                    query.exists(input)?;
                } else {
                    let predicate = query.disjunction(input, false)?;
                    query.steps.push(quote!(.filter(#predicate)));
                }
            } else if input.peek(kw::include) {
                if query.selected || query.grouped {
                    return Err(
                        input.error("include requires an entity result; use a join for DTO fields")
                    );
                }
                query.graph = true;
                input.parse::<kw::include>()?;
                loop {
                    let (path, _) = query.path(input, false)?;
                    query.steps.push(quote!(.include(#path)));
                    if !input.peek(Token![,]) {
                        break;
                    }
                    input.parse::<Token![,]>()?;
                }
            } else if input.peek(kw::order) {
                input.parse::<kw::order>()?;
                input.parse::<kw::by>()?;
                loop {
                    let field = if query.grouped {
                        query.aggregate(input)?
                    } else {
                        query.field(input)?
                    };
                    let direction: Ident = if input.peek(kw::asc) || input.peek(kw::desc) {
                        input.parse()?
                    } else {
                        return Err(input.error("expected asc or desc after the order field"));
                    };
                    let orm = &query.orm;
                    query.steps.push(if query.grouped {
                        quote!(.order_by((#field).#direction()))
                    } else {
                        quote!(.order_by(#orm::EntityColumnOrderExt::#direction(#field)))
                    });
                    if !input.peek(Token![,]) {
                        break;
                    }
                    input.parse::<Token![,]>()?;
                }
            } else if input.peek(kw::page) || input.peek(kw::take) {
                if window {
                    return Err(input.error("only one page or take clause is allowed"));
                }
                window = true;
                if input.peek(kw::take) {
                    input.parse::<kw::take>()?;
                    let limit = value(input)?;
                    query.steps.push(quote!(.take(#limit)));
                } else {
                    input.parse::<kw::page>()?;
                    let page = value(input)?;
                    input.parse::<kw::size>()?;
                    let size = value(input)?;
                    let orm = &query.orm;
                    query
                        .steps
                        .push(quote!(.paginate(#orm::PageRequest::new(#page, #size))));
                }
            } else {
                query.shape_clause(input)?;
            }
            input.parse::<Token![;]>()?;
        }
        Ok(query)
    }
}

impl Query {
    pub(super) fn expand(self) -> TokenStream {
        let Self {
            orm,
            model,
            source,
            fields,
            steps,
            setup,
            ..
        } = self;
        let base = Ident::new("__sql_orm_base", Span::mixed_site());
        quote!({
            let #base: #orm::DbSetQuery<#model> = #source;
            let #fields = <#model as #orm::EntityFields>::fields();
            #(#setup)*
            #base #(#steps)*
        })
    }

    fn field(&self, input: ParseStream<'_>) -> Result<TokenStream> {
        let alias: Ident = input.parse()?;
        input.parse::<Token![.]>()?;
        let member: Ident = input.parse()?;
        if alias == self.binding {
            let fields = &self.fields;
            return Ok(quote!(#fields.#member));
        }
        let name = alias.to_string();
        let fields = self.aliases.get(&name).ok_or_else(|| {
            syn::Error::new(alias.span(), format!("unknown query alias `{alias}`"))
        })?;
        Ok(quote!(#fields.#member.aliased(#name)))
    }

    fn disjunction(&self, input: ParseStream<'_>, having: bool) -> Result<TokenStream> {
        let mut left = self.conjunction(input, having)?;
        let orm = &self.orm;
        while input.peek(Token![||]) {
            input.parse::<Token![||]>()?;
            let right = self.conjunction(input, having)?;
            left = if having {
                quote!(#orm::AggregatePredicate::or(::std::vec![#left, #right]))
            } else {
                quote!(#orm::PredicateCompositionExt::or(#left, #right))
            };
        }
        Ok(left)
    }

    fn conjunction(&self, input: ParseStream<'_>, having: bool) -> Result<TokenStream> {
        let mut left = self.predicate(input, having)?;
        let orm = &self.orm;
        while input.peek(Token![&&]) {
            input.parse::<Token![&&]>()?;
            let right = self.predicate(input, having)?;
            left = if having {
                quote!(#orm::AggregatePredicate::and(::std::vec![#left, #right]))
            } else {
                quote!(#orm::PredicateCompositionExt::and(#left, #right))
            };
        }
        Ok(left)
    }

    fn predicate(&self, input: ParseStream<'_>, having: bool) -> Result<TokenStream> {
        let orm = &self.orm;
        if input.peek(Token![!]) {
            input.parse::<Token![!]>()?;
            let inner = self.predicate(input, having)?;
            return Ok(if having {
                quote!(#orm::AggregatePredicate::negate(#inner))
            } else {
                quote!(#orm::PredicateCompositionExt::not(#inner))
            });
        }
        if input.peek(syn::token::Paren) {
            let inner;
            parenthesized!(inner in input);
            let predicate = self.disjunction(&inner, having)?;
            if !inner.is_empty() {
                return Err(inner.error("unexpected token in predicate"));
            }
            return Ok(predicate);
        }
        let field = if having {
            self.aggregate(input)?
        } else {
            self.field(input)?
        };
        if !having && input.peek(kw::is) {
            input.parse::<kw::is>()?;
            let negative = input.parse::<Option<kw::not>>()?.is_some();
            input.parse::<kw::null>()?;
            return Ok(if negative {
                quote!(#orm::NullableFieldExt::is_not_null(#field))
            } else {
                quote!(#orm::NullableFieldExt::is_null(#field))
            });
        }
        if !having && input.peek(Token![in]) {
            input.parse::<Token![in]>()?;
            let list = value(input)?;
            return Ok(quote!(#orm::FieldPredicateExt::is_in(#field, #list)));
        }
        let span = input.span();
        let comparison = if input.peek(Token![==]) {
            input.parse::<Token![==]>()?;
            "eq"
        } else if input.peek(Token![!=]) {
            input.parse::<Token![!=]>()?;
            "ne"
        } else if input.peek(Token![>=]) {
            input.parse::<Token![>=]>()?;
            "gte"
        } else if input.peek(Token![<=]) {
            input.parse::<Token![<=]>()?;
            "lte"
        } else if input.peek(Token![>]) {
            input.parse::<Token![>]>()?;
            "gt"
        } else if input.peek(Token![<]) {
            input.parse::<Token![<]>()?;
            "lt"
        } else {
            return Err(input.error("expected a comparison, is null, is not null or in"));
        };
        let method = Ident::new(comparison, span);
        let rhs = value(input)?;
        Ok(if having {
            quote_spanned!(span=> (#field).#method(#orm::RawParam::into_sql_value(#rhs)))
        } else {
            quote_spanned!(span=> #orm::FieldPredicateExt::#method(#field, #rhs))
        })
    }
}

fn value(input: ParseStream<'_>) -> Result<TokenStream> {
    if input.peek(Token![@]) {
        input.parse::<Token![@]>()?;
        if input.peek(syn::token::Brace) {
            let expression: Block = input.parse()?;
            if let [syn::Stmt::Expr(expr, None)] = expression.stmts.as_slice() {
                Ok(quote!(#expr))
            } else {
                Ok(quote!(#expression))
            }
        } else {
            let name: Ident = input.parse()?;
            Ok(quote!(#name))
        }
    } else if input.peek(Lit) || input.peek(Token![-]) {
        let literal: Lit = input.parse()?;
        Ok(quote!(#literal))
    } else {
        Err(input.error("expected a literal, @name or @{ Rust expression }"))
    }
}
