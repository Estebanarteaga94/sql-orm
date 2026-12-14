use super::*;

pub(super) struct Conversion {
    codec: TokenStream,
    explicit_model_type: Option<Type>,
    operand: Option<Type>,
}

impl Conversion {
    pub(super) fn parse(
        options: &[&ExprMethodCall],
        explicit_model_type: Option<Type>,
    ) -> Result<Option<Self>> {
        let mut conversion = None;
        for call in options {
            let (encode, decode, operand) = match call.method.to_string().as_str() {
                "has_conversion" => {
                    let mut args = call.args.iter();
                    let (Some(Expr::Path(encode)), Some(Expr::Path(decode)), None) =
                        (args.next(), args.next(), args.next())
                    else {
                        return Err(Error::new_spanned(
                            call,
                            "expected has_conversion(encode, decode)",
                        ));
                    };
                    (
                        quote!(#encode),
                        quote!(#decode),
                        explicit_model_type.clone(),
                    )
                }
                "has_converter" => {
                    let Some(Expr::Path(path)) = call.args.first().filter(|_| call.args.len() == 1)
                    else {
                        return Err(Error::new_spanned(
                            call,
                            "expected has_converter(ConverterType)",
                        ));
                    };
                    let converter = quote!(<#path as ::sql_orm::core::ValueConverter>);
                    (
                        quote!(#converter::encode),
                        quote!(#converter::decode),
                        Some(syn::parse_quote!(#converter::Model)),
                    )
                }
                _ => continue,
            };
            if conversion.is_some() {
                return Err(Error::new_spanned(
                    call,
                    "specify a single value conversion",
                ));
            }
            conversion = Some(Self {
                codec: quote!(::sql_orm::core::conversion::Conversion::new(#encode, #decode)),
                explicit_model_type: explicit_model_type.clone(),
                operand,
            });
        }
        Ok(conversion)
    }

    pub(super) fn encode(&self, field: &Ident, getter: Option<&Path>) -> TokenStream {
        let value = match getter {
            Some(path) => quote!(&#path(record)),
            None => quote!(&record.#field),
        };
        let ty = &self.explicit_model_type;
        let annotation = ty.as_ref().map(|t| quote!(: &#t));
        let codec = &self.codec;
        quote!({ let value #annotation = #value; #codec.encode(value) })
    }

    pub(super) fn payload_binding(
        &self,
        map: &Path,
        index: usize,
        storage: &Type,
    ) -> Option<TokenStream> {
        let (domain, encode) = self.query_binding()?;
        Some(quote! {
            impl ::sql_orm::core::payload::PayloadColumn<#index, #domain> for #map {
                fn encode(value: &#domain) -> ::sql_orm::core::SqlValue { (#encode)(value) }
            }
            impl ::sql_orm::core::payload::PayloadColumn<#index, ::core::option::Option<#domain>> for #map {
                fn encode(value: &::core::option::Option<#domain>) -> ::sql_orm::core::SqlValue {
                    value.as_ref().map(#encode).unwrap_or(::sql_orm::core::SqlValue::TypedNull(
                        <#storage as ::sql_orm::core::SqlTypeMapping>::SQL_SERVER_TYPE))
                }
            }
        })
    }

    pub(super) fn query_binding(&self) -> Option<(&Type, TokenStream)> {
        let domain = self.operand.as_ref()?;
        let codec = &self.codec;
        Some((
            domain,
            quote!(|value: &#domain| ::sql_orm::core::SqlTypeMapping::to_sql_value(#codec.encode(value))),
        ))
    }

    pub(super) fn decode(&self, value: TokenStream, column: &LitStr) -> TokenStream {
        let codec = &self.codec;
        quote!(#codec.decode(#value, #column)?)
    }
}
