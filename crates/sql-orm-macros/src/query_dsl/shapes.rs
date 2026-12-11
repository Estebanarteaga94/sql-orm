use super::{Query, kw};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Ident, Result, Token, TypePath, braced, parenthesized, parse::ParseStream};

impl Query {
    fn compose(&mut self) {
        if !self.composed && !self.graph {
            self.steps.push(quote!(.composed()));
            self.composed = true;
        }
    }

    // Bind each typed descriptor once, so path expansion grows linearly with depth.
    fn bind(&mut self, expression: TokenStream) -> Ident {
        let name = Ident::new(
            &format!("__sql_orm_path_{}", self.setup.len()),
            Span::mixed_site(),
        );
        self.setup.push(quote!(let #name = #expression;));
        name
    }

    pub(super) fn path(
        &mut self,
        input: ParseStream<'_>,
        named: bool,
    ) -> Result<(TokenStream, Option<Ident>)> {
        let root: Ident = input.parse()?;
        if root != self.binding {
            return Err(syn::Error::new(
                root.span(),
                "navigation paths start at the root alias",
            ));
        }
        let mut fields = self.fields.clone();
        let mut prefix = None;
        loop {
            input.parse::<Token![.]>()?;
            let segment: Ident = input.parse()?;
            let mut relation = quote!(#fields.#segment);
            let last = !input.peek(Token![.]);
            let alias = if last && named {
                input.parse::<Token![as]>()?;
                let alias: Ident = input.parse()?;
                let name = alias.to_string();
                if alias == self.binding || self.aliases.contains_key(&name) {
                    return Err(syn::Error::new(
                        alias.span(),
                        "query alias already declared",
                    ));
                }
                relation = quote!((#relation).aliased(#name));
                Some(alias)
            } else {
                None
            };
            let hop = self.bind(relation);
            let orm = &self.orm;
            let path = match prefix {
                Some(parent) => quote!(#orm::IncludePath::then(#parent, #hop)),
                None => quote!(#hop),
            };
            if last {
                if let Some(alias) = &alias {
                    let target = self.bind(quote!(#hop.target_fields()));
                    self.aliases.insert(alias.to_string(), target);
                }
                return Ok((path, alias));
            }
            prefix = Some(path);
            fields = self.bind(quote!(#hop.target_fields()));
        }
    }

    fn relation_step(&mut self, step: TokenStream) {
        self.compose();
        self.steps.push(if self.graph {
            let orm = &self.orm;
            quote!(#step.unwrap_or_else(#orm::DbSetQueryIncludes::failed))
        } else {
            step
        });
    }

    pub(super) fn exists(&mut self, input: ParseStream<'_>) -> Result<()> {
        input.parse::<kw::exists>()?;
        let (path, alias) = self.path(input, true)?;
        let condition;
        parenthesized!(condition in input);
        let filter = self.disjunction(&condition, false)?;
        if !condition.is_empty() {
            return Err(condition.error("unexpected token in exists predicate"));
        }
        self.aliases.remove(&alias.unwrap().to_string());
        self.relation_step(quote!(.where_has_path(#path, #filter)));
        Ok(())
    }

    pub(super) fn shape_clause(&mut self, input: ParseStream<'_>) -> Result<()> {
        let orm = self.orm.clone();
        if input.peek(kw::inner) || input.peek(kw::left) {
            let kind: Ident = input.parse()?;
            input.parse::<kw::join>()?;
            let (path, _) = self.path(input, true)?;
            let method = Ident::new(&format!("{kind}_join_relation"), kind.span());
            self.relation_step(quote!(.#method(#path)));
        } else if input.peek(kw::group) {
            if self.selected || self.graph || self.grouped {
                return Err(input.error("group by requires unprojected input rows"));
            }
            input.parse::<kw::group>()?;
            input.parse::<kw::by>()?;
            let mut keys = Vec::new();
            loop {
                let field = self.field(input)?;
                keys.push(quote!(#orm::query::Expr::from(#field)));
                if !input.peek(Token![,]) {
                    break;
                }
                input.parse::<Token![,]>()?;
            }
            self.compose();
            self.grouped = true;
            self.steps.push(quote!(.group_by([#(#keys),*])));
        } else if input.peek(kw::having) {
            if !self.grouped {
                return Err(input.error("having requires an aggregate scope"));
            }
            input.parse::<kw::having>()?;
            let predicate = self.disjunction(input, true)?;
            self.steps.push(quote!(.having(#predicate)));
        } else if input.peek(kw::distinct) {
            if self.grouped {
                return Err(input.error("distinct applies to row queries"));
            }
            input.parse::<kw::distinct>()?;
            self.steps.push(quote!(.distinct()));
        } else if input.peek(kw::select) {
            self.select(input)?;
        } else {
            return Err(input.error("expected a query clause"));
        }
        Ok(())
    }

    fn select(&mut self, input: ParseStream<'_>) -> Result<()> {
        if self.graph || self.selected {
            return Err(input.error("select requires an unprojected query without includes; use a join for related DTO fields"));
        }
        input.parse::<kw::select>()?;
        let dto: TypePath = input.parse()?;
        let body;
        braced!(body in input);
        if body.is_empty() {
            return Err(body.error("expected a DTO field"));
        }
        let orm = &self.orm;
        let mut fields = Vec::new();
        let mut names = std::collections::BTreeSet::new();
        let mut scalar_report = false;
        while !body.is_empty() {
            let name: Ident = body.parse()?;
            let label = name.to_string();
            if !names.insert(label.clone()) {
                return Err(syn::Error::new(name.span(), "duplicate DTO field"));
            }
            body.parse::<Token![:]>()?;
            let aggregate = body.peek2(syn::token::Paren);
            if !self.grouped && !fields.is_empty() && scalar_report != aggregate {
                return Err(body.error("mixing row fields and aggregates requires group by"));
            }
            scalar_report = !self.grouped && aggregate;
            fields.push(if self.grouped || scalar_report {
                let expr = self.aggregate(&body)?;
                quote!((#expr).as_(#label))
            } else {
                let field = self.field(&body)?;
                quote!(#orm::ScalarExprExt::as_(#field, #label))
            });
            if body.is_empty() {
                break;
            }
            body.parse::<Token![,]>()?;
        }
        if scalar_report {
            self.compose();
            self.grouped = true;
            self.steps
                .push(quote!(.select_aggregate_as::<#dto>([#(#fields),*])));
        } else {
            self.steps.push(quote!(.select_as::<#dto>([#(#fields),*])));
        }
        self.selected = true;
        self.composed = true;
        Ok(())
    }

    pub(super) fn aggregate(&self, input: ParseStream<'_>) -> Result<TokenStream> {
        let orm = &self.orm;
        if !input.peek2(syn::token::Paren) {
            let key = self.field(input)?;
            return Ok(quote!(#orm::AggregateExpr::group_key(#key)));
        }
        let function: Ident = input.parse()?;
        let args;
        parenthesized!(args in input);
        let expression = match function.to_string().as_str() {
            "count_rows" => quote!(#orm::AggregateExpr::count_all()),
            "sum" | "avg" | "min" | "max" | "count" | "count_distinct" => {
                let field = self.field(&args)?;
                if function == "sum" {
                    quote!(#orm::NumericFieldExt::sum_expr(#field))
                } else if function == "avg" {
                    quote!(#orm::NumericFieldExt::avg_expr(#field))
                } else {
                    quote!(#orm::AggregateExpr::#function(#field))
                }
            }
            _ => {
                return Err(syn::Error::new(
                    function.span(),
                    "unknown aggregate function",
                ));
            }
        };
        if !args.is_empty() {
            return Err(args.error("unexpected aggregate argument"));
        }
        Ok(expression)
    }
}
