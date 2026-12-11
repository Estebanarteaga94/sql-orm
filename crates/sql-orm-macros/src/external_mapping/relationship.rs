use super::*;
use heck::{ToSnakeCase, ToUpperCamelCase};
use syn::ext::IdentExt;

struct Endpoint {
    owner: Path,
    field: Ident,
}

fn selector(call: &ExprMethodCall) -> Result<Endpoint> {
    let Some(Expr::Path(expr)) = call.args.first() else {
        return Err(Error::new_spanned(call, "expected Model::field"));
    };
    if call.args.len() != 1 || expr.qself.is_some() || expr.path.segments.len() < 2 {
        return Err(Error::new_spanned(call, "expected Model::field"));
    }
    let mut owner = expr.path.clone();
    let field = owner.segments.pop().unwrap().into_value().ident;
    owner.segments.pop_punct();
    Ok(Endpoint { owner, field })
}

fn navigation(call: &ExprMethodCall) -> Result<Endpoint> {
    let mut endpoint = selector(call)?;
    if endpoint.field.to_string().starts_with(char::is_uppercase) {
        endpoint.field = format_ident!(
            "{}",
            endpoint.field.to_string().to_snake_case(),
            span = endpoint.field.span()
        );
    }
    Ok(endpoint)
}

impl Endpoint {
    fn access(&self, many: bool) -> (TokenStream, TokenStream) {
        let field = &self.field;
        if many {
            (
                quote!(|p|::core::mem::take(&mut p.#field)),
                quote!(|p,children|p.#field=children),
            )
        } else {
            (
                quote!(|p|::sql_orm::core::MappedSingular::take_value(&mut p.#field).into_iter().collect()),
                quote!(|p,mut children|::sql_orm::core::MappedSingular::assign(&mut p.#field,children.pop())),
            )
        }
    }
    fn descriptor(
        &self,
        map: &Path,
        target: &Type,
        index: usize,
        link_symbol: &Ident,
        inverse: bool,
        many: bool,
    ) -> TokenStream {
        let Endpoint { owner, field } = self;
        let map_ident = &map.segments.last().unwrap().ident;
        let symbol = syn::parse_str::<Ident>(&field.unraw().to_string().to_upper_camel_case())
            .unwrap_or_else(|_| field.clone());
        let (source, destination, side, direction) = if inverse {
            (quote!(#target), quote!(#map), quote!(inverse), "Inverse")
        } else {
            (quote!(#map), quote!(#target), quote!(navigation), "Direct")
        };
        let marker = format_ident!("__{}{}{}{}", map_ident, direction, symbol, index);
        let extension = format_ident!("{}{}{}Navigation", map_ident, link_symbol, direction);
        let src = quote!(::sql_orm::core::MappingSource<#source>);
        let dst = quote!(::sql_orm::core::MappingSource<#destination>);
        let (assign, supports) = if many {
            (
                quote! { model.#field = values.into_iter().map(|v| v.0).collect::<::std::vec::Vec<_>>(); },
                quote!(kind == ::sql_orm::NavigationKind::HasMany),
            )
        } else {
            (
                quote! {
                   let value = ::sql_orm::core::singular_value(name, values)?.map(|v| v.0);
                   ::sql_orm::core::MappedSingular::assign(&mut model.#field, value);
                },
                quote!(matches!(
                    kind,
                    ::sql_orm::NavigationKind::HasOne | ::sql_orm::NavigationKind::BelongsTo
                )),
            )
        };
        let (take, put) = self.access(many);
        let collection =
            many.then(|| quote!(impl ::sql_orm::core::CollectionCardinality for #marker {}));
        quote! {
            #[doc(hidden)]
            pub struct #marker;
            #collection
            impl ::sql_orm::IncludeCardinality<#src, #dst> for #marker {
                fn assign(root: &mut #src, name: &str, values: ::std::vec::Vec<#dst>) -> ::core::result::Result<(), ::sql_orm::core::OrmError> {
                    let model: &mut #owner = &mut root.0;
                    #assign
                    Ok(())
                }
                fn tracked_edge()->Option<::sql_orm::MappedEdge>{
                    Some(|graph,id,parent,original,paths|graph.mapped_edge::<#source,#destination>(
                        id,(parent,original),paths,#map::__SQL_ORM_RELATIONSHIPS[#index].#side.as_ref().unwrap(),#take,#put))
                }
                fn supports(kind: ::sql_orm::NavigationKind) -> bool { #supports }
            }
            #[allow(non_upper_case_globals)]
            pub trait #extension {
                const #symbol: ::sql_orm::Relation<#src, #dst, #marker> =
                    ::sql_orm::Relation::from_endpoint(
                        #map::__SQL_ORM_RELATIONSHIPS[#index].#side.as_ref().unwrap());
            }
            impl #extension for #owner {}
        }
    }
}

pub(super) struct Link {
    target: Type,
    pub(super) foreign_key: Ident,
    name: Option<LitStr>,
    navigation: Option<Endpoint>,
    inverse: Option<(Endpoint, bool)>,
    unique: bool,
}

impl Link {
    pub(super) fn added_edge(&self, map: &Path, index: usize) -> Option<TokenStream> {
        let (inverse, many) = self.inverse.as_ref()?;
        let principal = &self.target;
        let (take, put) = inverse.access(*many);
        Some(quote!(graph.register_added_edge::<#principal>(
            #map::__SQL_ORM_RELATIONSHIPS[#index].inverse.as_ref().unwrap().rust_field,
            |graph,id,parent,original,paths| graph.mapped_edge::<#principal,#map>(id,(parent,original),paths,#map::__SQL_ORM_RELATIONSHIPS[#index].inverse.as_ref().unwrap(),#take,#put),
            |graph,id,parent|graph.add_mapped_edge::<#principal,#map>(
            id,parent,#map::__SQL_ORM_RELATIONSHIPS[#index].inverse.as_ref().unwrap(),#take,#put));))
    }
    pub(super) fn forward_field(&self) -> Option<&Ident> {
        self.navigation.as_ref().map(|n| &n.field)
    }
    pub(super) fn parse(chain: &[&ExprMethodCall], model: &Ident) -> Result<Self> {
        let root = chain[0];
        let target = root
            .turbofish
            .as_ref()
            .and_then(|args| match args.args.first() {
                Some(GenericArgument::Type(ty)) if args.args.len() == 1 && root.args.is_empty() => {
                    Some(ty.clone())
                }
                _ => None,
            })
            .ok_or_else(|| Error::new_spanned(root, "expected belongs_to::<TargetMap>()"))?;
        let mut fk = None;
        let mut name = None;
        let mut forward = None;
        let mut inverse = None;
        let mut unique = false;
        for call in &chain[1..] {
            if call.turbofish.is_some() {
                return Err(Error::new_spanned(
                    call,
                    "unexpected relationship type argument",
                ));
            }
            match call.method.to_string().as_str() {
                "foreign_key" if fk.is_none() => {
                    let endpoint = selector(call)?;
                    if !endpoint.owner.is_ident(model) {
                        return Err(Error::new_spanned(
                            endpoint.owner,
                            "foreign key must belong to the dependent model",
                        ));
                    }
                    fk = Some(endpoint.field);
                }
                "navigation" if forward.is_none() => forward = Some(navigation(call)?),
                "inverse_many" | "inverse_one" if inverse.is_none() => {
                    inverse = Some((navigation(call)?, call.method == "inverse_many"))
                }
                "name" if name.is_none() => name = Some(string(call)?),
                "unique" if !unique && call.args.is_empty() => unique = true,
                _ => {
                    return Err(Error::new_spanned(
                        &call.method,
                        "duplicate or unsupported relationship option",
                    ));
                }
            }
        }
        if let Some((_, many)) = &inverse {
            if unique == *many {
                return Err(Error::new_spanned(
                    root,
                    "inverse_one requires unique(), inverse_many requires a non-unique link",
                ));
            }
        }
        Ok(Self {
            target,
            foreign_key: fk
                .ok_or_else(|| Error::new_spanned(root, "missing foreign_key(Model::field)"))?,
            name,
            navigation: forward,
            inverse,
            unique,
        })
    }
}

#[derive(Default)]
pub(super) struct Links {
    pub checks: Vec<TokenStream>,
    pub endpoints: Vec<TokenStream>,
    pub selectors: Vec<TokenStream>,
    pub declarations: Vec<TokenStream>,
    pub forward_fields: Vec<Ident>,
    pub forward_indices: Vec<usize>,
    pub indexes: Vec<TokenStream>,
}

impl Links {
    pub(super) fn resolve(
        links: &[Link],
        fields: &[Property],
        model: &Path,
        map: &Path,
        table: &LitStr,
        schema: &LitStr,
    ) -> Result<Self> {
        let mut out = Self::default();
        let mut keys = HashSet::new();
        let mut names = HashSet::new();
        let mut selector_names = HashSet::new();
        let mut inverses = HashSet::new();
        let model_name = &model.segments.last().unwrap().ident;
        for (i, link) in links.iter().enumerate() {
            let field = fields
                .iter()
                .find(|f| f.name == link.foreign_key)
                .ok_or_else(|| {
                    Error::new_spanned(
                        &link.foreign_key,
                        "foreign key must be a registered scalar field",
                    )
                })?;
            let col = &field.column;
            let ty = &field.ty;
            let target = &link.target;
            let name = link.name.clone().unwrap_or_else(|| {
                LitStr::new(&format!("fk_{}_{}", table.value(), col.value()), col.span())
            });
            if !keys.insert(col.value()) || !names.insert(name.value().to_lowercase()) {
                return Err(Error::new_spanned(
                    col,
                    "duplicate foreign key column or constraint name",
                ));
            }
            let field_name = field.name.unraw().to_string();
            let selector = crate::foreign_key_symbol(&field_name, |s| selector_names.contains(s));
            selector_names.insert(selector.to_string());
            out.selectors.push(quote! {
                pub const #selector: ::sql_orm::core::ForeignKeyLink<::sql_orm::core::MappingSource<Self>, ::sql_orm::core::MappingSource<#target>> =
                    ::sql_orm::core::ForeignKeyLink::new(#field_name, &Self::__SQL_ORM_RELATIONSHIPS[#i].foreign_key);
            });
            let key = quote!(<#target as ::sql_orm::core::MappedPrimaryKey>);

            out.checks.push(quote! {
                const _: () = {
                    fn compatible<T: ::sql_orm::core::ReferencesKey<#key::Key>>() {}
                    let _ = compatible::<#ty>;
                };
            });
            let forward = if let Some(endpoint) = &link.navigation {
                let field = &endpoint.field;
                if out.forward_fields.contains(field) || fields.iter().any(|f| f.name == *field) {
                    return Err(Error::new_spanned(field, "duplicate navigation field"));
                }
                out.endpoints
                    .push(endpoint.descriptor(map, target, i, &selector, false, false));
                out.forward_indices.push(i);
                out.forward_fields.push(field.clone());
                let name = field.unraw().to_string();
                quote!(Some(#name))
            } else {
                quote!(None)
            };
            let inverse = if let Some((endpoint, many)) = &link.inverse {
                let field = &endpoint.field;
                if !inverses.insert((quote!(#target).to_string(), field.to_string())) {
                    return Err(Error::new_spanned(
                        field,
                        "duplicate inverse navigation field",
                    ));
                }
                out.endpoints
                    .push(endpoint.descriptor(map, target, i, &selector, true, *many));
                let kind = if *many {
                    quote!(HasMany)
                } else {
                    quote!(HasOne)
                };
                let name = field.unraw().to_string();
                quote!(Some((#name, ::sql_orm::core::NavigationKind::#kind)))
            } else {
                quote!(None)
            };
            out.declarations.push(quote! {
                ::sql_orm::core::MappedRelationship::new(
                    ::sql_orm::core::ForeignKeyMetadata::new(#name, &[#col], #key::SCHEMA, #key::TABLE,
                        &[#key::KEY_COLUMN], ::sql_orm::core::ReferentialAction::NoAction, ::sql_orm::core::ReferentialAction::NoAction),
                    (stringify!(#model_name), #schema, #table), #key::MODEL_NAME, #forward, #inverse)
            });
            if link.unique {
                let index = format!("ux_{}_{}", table.value(), col.value());
                out.indexes
                    .push(quote!(::sql_orm::core::IndexMetadata { name: #index,
                    columns: &[::sql_orm::core::IndexColumnMetadata::asc(#col)], unique: true }));
            }
        }
        Ok(out)
    }
}
