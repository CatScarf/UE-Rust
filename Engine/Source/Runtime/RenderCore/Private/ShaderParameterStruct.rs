use proc_macro::{Delimiter, TokenStream, TokenTree};

/// Check the explicit C layout before deriving the typed upload interface.
fn shader_type(input: TokenStream) -> Result<String, &'static str> {
    let mut c_layout = false;
    let mut tokens = input.into_iter();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket => {
                let mut attribute = group.stream().into_iter();
                if matches!(attribute.next(),Some(TokenTree::Ident(name)) if name.to_string()=="repr")
                    && let Some(TokenTree::Group(repr)) = attribute.next()
                {
                    c_layout |= repr
                        .stream()
                        .into_iter()
                        .any(|item| matches!(item,TokenTree::Ident(word) if word.to_string()=="C"));
                }
            }
            TokenTree::Ident(keyword) if keyword.to_string() == "struct" => {
                if !c_layout {
                    return Err("Shader parameters require repr(C)");
                }
                if let Some(TokenTree::Ident(name)) = tokens.next()
                    && matches!(tokens.next(),Some(TokenTree::Group(body)) if body.delimiter()==Delimiter::Brace)
                {
                    return Ok(name.to_string());
                }
                return Err("Expected a non-generic shader parameter struct with named fields");
            }
            _ => {}
        }
    }
    Err("FShaderParameters requires a struct")
}

/// Construct a compiler diagnostic even when the emitted tokens cannot be parsed.
fn diagnostic(message: &str) -> TokenStream {
    use proc_macro as pm;
    let reason = TokenTree::Literal(pm::Literal::string(message));
    TokenStream::from_iter([
        TokenTree::Ident(pm::Ident::new("compile_error", pm::Span::call_site())),
        TokenTree::Punct(pm::Punct::new('!', pm::Spacing::Alone)),
        TokenTree::Group(pm::Group::new(Delimiter::Brace, reason.into())),
    ])
}

/// Require a Pod layout consisting of complete, aligned shader registers.
#[proc_macro_derive(FShaderParameters)]
pub fn derive_shader_parameters(input: TokenStream) -> TokenStream {
    let code = match shader_type(input) {
        Ok(name) => format!(
            "
            const _: () = {{
                assert!(::core::mem::size_of::<{name}>() > 0);
                assert!(::core::mem::size_of::<{name}>().is_multiple_of(16));
                assert!(::core::mem::align_of::<{name}>() == 16);
            }};
            impl ::render_core::FShaderParameterStruct for {name} {{}}
        "
        ),
        Err(message) => return diagnostic(message),
    };
    match code.parse() {
        Ok(output) => output,
        Err(error) => diagnostic(&format!("Generate shader parameter layout: {error}")),
    }
}
