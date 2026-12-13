use proc_macro::{Delimiter, Group, Ident, TokenStream, TokenTree};

/// Reflect an ordinary named Rust structure without a build-time schema file.
#[proc_macro_derive(UStruct)]
pub fn derive_struct(input: TokenStream) -> TokenStream {
    expand(input, false)
}

/// Reflect an object class with a checked instance predicate.
#[proc_macro_derive(UClass)]
pub fn derive_class(input: TokenStream) -> TokenStream {
    expand(input, true)
}

/// Emit an ordinary compiler diagnostic for unsupported declarations.
fn diagnostic(reason: &str) -> TokenStream {
    use proc_macro::{Literal, Punct, Spacing, Span};
    let arg = TokenStream::from(TokenTree::Literal(Literal::string(reason)));
    [
        TokenTree::Ident(Ident::new("compile_error", Span::call_site())),
        TokenTree::Punct(Punct::new('!', Spacing::Alone)),
        TokenTree::Group(Group::new(Delimiter::Brace, arg)),
    ]
    .into_iter()
    .collect()
}

/// Extract each field name and its complete type, leaving nested groups intact.
fn fields(body: Group) -> Result<Vec<(Ident, TokenStream)>, String> {
    let mut fields = Vec::new();
    let mut tokens = body.stream().into_iter().peekable();
    while tokens.peek().is_some() {
        let name = loop {
            match tokens.next() {
                Some(TokenTree::Ident(i)) if i.to_string() == "pub" => {
                    if matches!(tokens.peek(),Some(TokenTree::Group(g)) if g.delimiter()==Delimiter::Parenthesis)
                    {
                        tokens.next();
                    }
                }
                Some(TokenTree::Ident(i)) => break i,
                Some(TokenTree::Punct(p)) if p.as_char() == '#' => {
                    if !matches!(tokens.next(),Some(TokenTree::Group(g)) if g.delimiter()==Delimiter::Bracket)
                    {
                        return Err("Malformed field attribute".into());
                    }
                }
                _ => return Err("Expected a named field".into()),
            }
        };
        if !matches!(tokens.next(),Some(TokenTree::Punct(p)) if p.as_char()==':') {
            return Err(format!("Missing type for {name}"));
        }
        let mut ty = TokenStream::new();
        let mut depth = 0usize;
        for token in tokens.by_ref() {
            if let TokenTree::Punct(p) = &token {
                match p.as_char() {
                    '<' => depth += 1,
                    '>' => depth = depth.saturating_sub(1),
                    ',' if depth == 0 => break,
                    _ => {}
                }
            }
            ty.extend([token]);
        }
        if ty.is_empty() || depth != 0 {
            return Err(format!("Invalid reflected type for {name}"));
        }
        fields.push((name, ty));
    }
    Ok(fields)
}

/// Generate layout constants and safe accessors in the declaring module.
fn expand(input: TokenStream, class: bool) -> TokenStream {
    let mut tokens = input.into_iter();
    if !tokens.any(|t| matches!(t,TokenTree::Ident(i) if i.to_string()=="struct")) {
        return diagnostic("Reflection requires a struct");
    }
    let Some(TokenTree::Ident(owner)) = tokens.next() else {
        return diagnostic("Missing reflected type name");
    };
    let Some(TokenTree::Group(body)) = tokens.next() else {
        return diagnostic("Expected a non-generic struct with named fields");
    };
    if body.delimiter() != Delimiter::Brace {
        return diagnostic("Tuple structs are not supported");
    }
    let items = match fields(body) {
        Ok(v) => v,
        Err(e) => return diagnostic(&e),
    };
    let mut props = String::new();
    for (name, ty) in items {
        props.push_str(&format!(r#"
            ::core_uobject::FProperty{{
                name:stringify!({name}),rust_type:stringify!({ty}),
                offset: ::core::mem::offset_of!({owner},{name}),size: ::core::mem::size_of::<{ty}>(),
                read:|obj|Some(&obj.downcast_ref::<{owner}>()?.{name}),
                write:|obj|Some(&mut obj.downcast_mut::<{owner}>()?.{name}),
            }},"#));
    }
    let mut code = format!(
        r#"
        impl ::core_uobject::StaticStruct for {owner}{{
            const STRUCT:&'static ::core_uobject::UStruct=&::core_uobject::UStruct{{
                name:stringify!({owner}),size: ::core::mem::size_of::<{owner}>(),
                alignment: ::core::mem::align_of::<{owner}>(),properties:&[{props}],
            }};
        }}"#
    );
    if class {
        code.push_str(&format!(
            r#"
            impl ::core_uobject::StaticClass for {owner}{{
                const CLASS:&'static ::core_uobject::UClass=&::core_uobject::UClass{{
                    structure:<Self as ::core_uobject::StaticStruct>::STRUCT,
                    is_instance:|obj|obj.is::<Self>(),
                }};
            }}"#
        ));
    }
    match code.parse() {
        Ok(tokens) => tokens,
        Err(e) => diagnostic(&format!("Reflection for {owner} failed: {e}")),
    }
}
