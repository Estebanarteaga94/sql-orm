use super::*;

pub(super) struct Conversion {
    codec: TokenStream,
    explicit_model_type: Option<Type>,
}

impl Conversion {
    pub(super) fn parse(
        options: &[&ExprMethodCall],
        explicit_model_type: Option<Type>,
    ) -> Result<Option<Self>> {
        let mut conversion = None;
        for call in options {
            let (encode, decode) = match call.method.to_string().as_str() {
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
                    (quote!(#encode), quote!(#decode))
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
                    (quote!(#converter::encode), quote!(#converter::decode))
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

    pub(super) fn decode(&self, value: TokenStream, column: &LitStr) -> TokenStream {
        let codec = &self.codec;
        quote!(#codec.decode(#value, #column)?)
    }
}
