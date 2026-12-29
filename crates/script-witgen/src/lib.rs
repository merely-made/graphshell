mod cross;
mod wire;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use heck::{ToSnakeCase, ToUpperCamelCase};
use wit_parser::{
    Function, FunctionKind, Handle, InterfaceId, PackageId, Resolve, Type, TypeDefKind, TypeId,
    TypeOwner,
};

pub use cross::generate_cross;
pub use wire::{generate_rpc, generate_wire};

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "trait", "true", "try", "type", "unsafe", "use", "where",
    "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof",
    "unsized", "virtual", "yield",
];

fn ident(name: &str) -> String {
    let snake = name.to_snake_case();
    match snake.as_str() {
        "self" | "super" | "crate" => format!("{snake}_"),
        s if KEYWORDS.contains(&s) => format!("r#{snake}"),
        _ => snake,
    }
}

fn type_name(name: &str) -> String {
    let camel = name.to_upper_camel_case();
    if camel == "Self" {
        format!("{camel}_")
    } else {
        camel
    }
}

fn const_name(name: &str) -> String {
    name.to_snake_case().to_uppercase()
}

pub fn generate(wit: &Path, interface: &str) -> Result<String> {
    generate_with(wit, interface, &[])
}

pub fn generate_with(wit: &Path, interface: &str, bound: &[(&str, &str)]) -> Result<String> {
    let (resolve, package) = read(wit)?;
    let mut elsewhere = BTreeMap::new();
    for (name, path) in bound {
        elsewhere.insert(named(&resolve, package, name)?, (*path).to_string());
    }
    bind(&resolve, named(&resolve, package, interface)?, elsewhere)
}

pub fn generate_interface(resolve: &Resolve, id: InterfaceId) -> Result<String> {
    bind(resolve, id, BTreeMap::new())
}

fn read(wit: &Path) -> Result<(Resolve, PackageId)> {
    let mut resolve = Resolve::default();
    let package = resolve.push_file(wit)?;
    Ok((resolve, package))
}

fn named(resolve: &Resolve, package: PackageId, interface: &str) -> Result<InterfaceId> {
    resolve.packages[package]
        .interfaces
        .get(interface)
        .copied()
        .with_context(|| format!("no interface `{interface}`"))
}

fn bind(
    resolve: &Resolve,
    id: InterfaceId,
    elsewhere: BTreeMap<InterfaceId, String>,
) -> Result<String> {
    let mut deps = Vec::new();
    borrowed(resolve, id, &mut deps)?;
    let mut out = String::new();
    for &dep in deps.iter().filter(|dep| !elsewhere.contains_key(*dep)) {
        let mut g = Gen {
            resolve,
            top: id,
            current: dep,
            elsewhere: &elsewhere,
            wire_only: false,
            out: String::new(),
        };
        g.types()?;
        writeln!(
            out,
            "pub mod {} {{\n    use super::*;\n{}}}",
            module(resolve, dep),
            g.out
        )?;
    }
    let mut g = Gen {
        resolve,
        top: id,
        current: id,
        elsewhere: &elsewhere,
        wire_only: false,
        out: String::new(),
    };
    g.types()?;
    let functions: Vec<&Function> = resolve.interfaces[id].functions.values().collect();
    g.handler(&functions)?;
    g.client(&functions)?;
    out.push_str(&g.out);
    Ok(out)
}

fn module(resolve: &Resolve, id: InterfaceId) -> String {
    let iface = &resolve.interfaces[id];
    let name = iface.name.as_deref().unwrap_or("anonymous");
    match iface.package {
        Some(p) => {
            let pkg = &resolve.packages[p].name;
            format!(
                "{}_{}_{}",
                ident(&pkg.namespace),
                ident(&pkg.name),
                ident(name)
            )
            .replace("r#", "")
        },
        None => ident(name).replace("r#", ""),
    }
}

fn borrowed(resolve: &Resolve, id: InterfaceId, deps: &mut Vec<InterfaceId>) -> Result<()> {
    for &ty in resolve.interfaces[id].types.values() {
        if let TypeDefKind::Type(Type::Id(other)) = resolve.types[ty].kind {
            match resolve.types[other].owner {
                TypeOwner::Interface(o) if o != id && !deps.contains(&o) => {
                    borrowed(resolve, o, deps)?;
                    deps.push(o);
                },
                TypeOwner::World(_) => bail!("unsupported type owned by a world"),
                _ => {},
            }
        }
    }
    Ok(())
}

struct Gen<'a> {
    resolve: &'a Resolve,
    top: InterfaceId,
    current: InterfaceId,
    elsewhere: &'a BTreeMap<InterfaceId, String>,
    wire_only: bool,
    out: String,
}

impl Gen<'_> {
    fn types(&mut self) -> Result<()> {
        for (name, &ty) in &self.resolve.interfaces[self.current].types {
            self.typedef(name, ty)?;
        }
        Ok(())
    }

    fn ty(&self, ty: &Type) -> Result<String> {
        Ok(match ty {
            Type::Bool => "bool".into(),
            Type::U8 => "u8".into(),
            Type::U16 => "u16".into(),
            Type::U32 => "u32".into(),
            Type::U64 => "u64".into(),
            Type::S8 => "i8".into(),
            Type::S16 => "i16".into(),
            Type::S32 => "i32".into(),
            Type::S64 => "i64".into(),
            Type::F32 => "f32".into(),
            Type::F64 => "f64".into(),
            Type::Char => "char".into(),
            Type::String => "String".into(),
            Type::Id(id) => {
                let def = &self.resolve.types[*id];
                if let Some(name) = &def.name {
                    return self.path(def.owner, name);
                }
                self.anon(&def.kind)?
            },
            other => bail!("unsupported type {other:?}"),
        })
    }

    fn path(&self, owner: TypeOwner, name: &str) -> Result<String> {
        let TypeOwner::Interface(owner) = owner else {
            bail!("unsupported type owned by a world");
        };
        if owner == self.current {
            return Ok(type_name(name));
        }
        if let Some(path) = self.elsewhere.get(&owner) {
            return Ok(format!("{path}::{}", type_name(name)));
        }
        let up = if self.current == self.top {
            ""
        } else {
            "super::"
        };
        Ok(format!(
            "{up}{}::{}",
            module(self.resolve, owner),
            type_name(name)
        ))
    }

    fn anon(&self, kind: &TypeDefKind) -> Result<String> {
        Ok(match kind {
            TypeDefKind::List(t) => format!("Vec<{}>", self.ty(t)?),
            TypeDefKind::Option(t) => format!("Option<{}>", self.ty(t)?),
            TypeDefKind::Result(r) => {
                format!("Result<{}, {}>", self.opt(&r.ok)?, self.opt(&r.err)?)
            },
            TypeDefKind::Tuple(t) if !(1..=16).contains(&t.types.len()) => {
                bail!("unsupported tuple of {}", t.types.len())
            },
            TypeDefKind::Tuple(t) => {
                let parts: Result<Vec<_>> = t.types.iter().map(|t| self.ty(t)).collect();
                format!("({},)", parts?.join(", "))
            },
            TypeDefKind::Handle(Handle::Own(r) | Handle::Borrow(r)) => {
                let def = &self.resolve.types[*r];
                self.path(def.owner, def.name.as_deref().context("unnamed resource")?)?
            },
            TypeDefKind::Type(t) => self.ty(t)?,
            TypeDefKind::Map(..) => bail!("unsupported map"),
            TypeDefKind::FixedLengthList(..) => bail!("unsupported fixed-length list"),
            TypeDefKind::Future(_) => bail!("unsupported future"),
            TypeDefKind::Stream(_) => bail!("unsupported stream"),
            other => bail!("unsupported anonymous type {other:?}"),
        })
    }

    fn opt(&self, ty: &Option<Type>) -> Result<String> {
        ty.as_ref().map_or(Ok("()".into()), |t| self.ty(t))
    }

    fn typedef(&mut self, name: &str, id: TypeId) -> Result<()> {
        let rust = type_name(name);
        let out = &mut String::new();
        match &self.resolve.types[id].kind {
            kind @ (TypeDefKind::Type(_)
            | TypeDefKind::List(_)
            | TypeDefKind::Option(_)
            | TypeDefKind::Result(_)
            | TypeDefKind::Tuple(_)
            | TypeDefKind::Handle(_)
            | TypeDefKind::Map(..)
            | TypeDefKind::FixedLengthList(..)
            | TypeDefKind::Future(_)
            | TypeDefKind::Stream(_)) => writeln!(out, "pub type {rust} = {};", self.anon(kind)?)?,
            TypeDefKind::Resource => {
                writeln!(
                    out,
                    "#[derive(Clone, Debug, PartialEq, Eq)]\n\
                     pub struct {rust}(pub Vec<u8>);\n\
                     impl Wire for {rust} {{\n\
                     \x20   fn put(&self, out: &mut Vec<u8>) {{ self.0.put(out) }}\n\
                     \x20   fn take(input: &mut &[u8]) -> std::io::Result<Self> {{ Ok(Self(Wire::take(input)?)) }}\n\
                     }}"
                )?;
            },
            TypeDefKind::Record(r) => {
                if !self.wire_only {
                    writeln!(
                        out,
                        "#[derive(Clone, Debug, PartialEq)]\npub struct {rust} {{"
                    )?;
                    for f in &r.fields {
                        writeln!(out, "    pub {}: {},", ident(&f.name), self.ty(&f.ty)?)?;
                    }
                    writeln!(out, "}}")?;
                }
                writeln!(
                    out,
                    "impl Wire for {rust} {{\n    fn put(&self, out: &mut Vec<u8>) {{"
                )?;
                for f in &r.fields {
                    writeln!(out, "        self.{}.put(out);", ident(&f.name))?;
                }
                writeln!(
                    out,
                    "    }}\n    fn take(input: &mut &[u8]) -> std::io::Result<Self> {{\n        Ok(Self {{"
                )?;
                for f in &r.fields {
                    writeln!(out, "            {}: Wire::take(input)?,", ident(&f.name))?;
                }
                writeln!(out, "        }})\n    }}\n}}")?;
            },
            TypeDefKind::Variant(v) => {
                if !self.wire_only {
                    writeln!(
                        out,
                        "#[derive(Clone, Debug, PartialEq)]\npub enum {rust} {{"
                    )?;
                    for c in &v.cases {
                        let case = type_name(&c.name);
                        match &c.ty {
                            Some(t) => writeln!(out, "    {case}({}),", self.ty(t)?)?,
                            None => writeln!(out, "    {case},")?,
                        }
                    }
                    writeln!(out, "}}")?;
                }
                writeln!(
                    out,
                    "impl Wire for {rust} {{\n    fn put(&self, out: &mut Vec<u8>) {{\n        match self {{"
                )?;
                for (i, c) in v.cases.iter().enumerate() {
                    let case = type_name(&c.name);
                    match &c.ty {
                        Some(_) => writeln!(
                            out,
                            "            Self::{case}(v) => {{ put_disc(out, {i}); v.put(out) }},"
                        )?,
                        None => writeln!(out, "            Self::{case} => put_disc(out, {i}),")?,
                    }
                }
                writeln!(
                    out,
                    "        }}\n    }}\n    fn take(input: &mut &[u8]) -> std::io::Result<Self> {{\n        Ok(match take_disc(input)? {{"
                )?;
                for (i, c) in v.cases.iter().enumerate() {
                    let case = type_name(&c.name);
                    match &c.ty {
                        Some(_) => {
                            writeln!(out, "            {i} => Self::{case}(Wire::take(input)?),")?
                        },
                        None => writeln!(out, "            {i} => Self::{case},")?,
                    }
                }
                writeln!(
                    out,
                    "            d => return Err(bad(format!(\"unknown {name} case {{d}}\"))),\n        }})\n    }}\n}}"
                )?;
            },
            TypeDefKind::Enum(e) => {
                if !self.wire_only {
                    writeln!(
                        out,
                        "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\npub enum {rust} {{"
                    )?;
                    for c in &e.cases {
                        writeln!(out, "    {},", type_name(&c.name))?;
                    }
                    writeln!(out, "}}")?;
                }
                writeln!(
                    out,
                    "impl Wire for {rust} {{\n    fn put(&self, out: &mut Vec<u8>) {{ put_disc(out, *self as u32) }}\n    \
                     fn take(input: &mut &[u8]) -> std::io::Result<Self> {{\n        Ok(match take_disc(input)? {{"
                )?;
                for (i, c) in e.cases.iter().enumerate() {
                    writeln!(out, "            {i} => Self::{},", type_name(&c.name))?;
                }
                writeln!(
                    out,
                    "            d => return Err(bad(format!(\"unknown {name} case {{d}}\"))),\n        }})\n    }}\n}}"
                )?;
            },
            TypeDefKind::Flags(f) => {
                if f.flags.len() > 64 {
                    bail!("unsupported flags of {}", f.flags.len());
                }
                let bytes = f.flags.len().div_ceil(8);
                writeln!(
                    out,
                    "#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]\n\
                     pub struct {rust}(pub u64);\nimpl {rust} {{"
                )?;
                for (i, flag) in f.flags.iter().enumerate() {
                    writeln!(
                        out,
                        "    pub const {}: Self = Self(1 << {i});",
                        const_name(&flag.name)
                    )?;
                }
                writeln!(
                    out,
                    "    pub fn contains(self, other: Self) -> bool {{ self.0 & other.0 == other.0 }}\n}}\n\
                     impl Wire for {rust} {{\n\
                     \x20   fn put(&self, out: &mut Vec<u8>) {{ put_flags(out, self.0, {bytes}) }}\n\
                     \x20   fn take(input: &mut &[u8]) -> std::io::Result<Self> {{ take_flags(input, {count}).map(Self) }}\n\
                     }}",
                    count = f.flags.len()
                )?;
            },
            other => bail!("unsupported type definition `{name}`: {other:?}"),
        }
        self.out.push_str(out);
        Ok(())
    }

    fn shape<'f>(
        &self,
        f: &'f Function,
    ) -> Result<(String, Option<String>, &'f [wit_parser::Param])> {
        let resource = |r: &TypeId| -> Result<String> {
            self.resolve.types[*r]
                .name
                .clone()
                .context("unnamed resource")
        };
        match &f.kind {
            FunctionKind::Freestanding | FunctionKind::AsyncFreestanding => {
                Ok((ident(&f.name), None, &f.params))
            },
            FunctionKind::Method(r) | FunctionKind::AsyncMethod(r) => {
                let res = resource(r)?;
                let method = f.name.rsplit('.').next().unwrap();
                Ok((
                    ident(&format!("{res}-{method}")),
                    Some(type_name(&res)),
                    &f.params[1..],
                ))
            },
            FunctionKind::Static(r) | FunctionKind::AsyncStatic(r) => {
                let res = resource(r)?;
                let name = f.name.rsplit('.').next().unwrap();
                Ok((ident(&format!("{res}-{name}")), None, &f.params))
            },
            FunctionKind::Constructor(r) => {
                Ok((ident(&format!("{}-new", resource(r)?)), None, &f.params))
            },
            other => bail!("unsupported function kind {other:?} for `{}`", f.name),
        }
    }

    fn key(f: &Function) -> &str {
        f.name.rsplit(']').next().unwrap_or(&f.name)
    }

    fn resources(&self) -> Vec<(String, String)> {
        self.resolve.interfaces[self.current]
            .types
            .iter()
            .filter(|(_, id)| matches!(self.resolve.types[**id].kind, TypeDefKind::Resource))
            .map(|(n, _)| (type_name(n), format!("[drop]{n}")))
            .collect()
    }

    fn handler(&mut self, functions: &[&Function]) -> Result<()> {
        let mut trait_src = String::from("pub trait Handler {\n");
        let mut arms = String::new();
        for f in functions {
            let key = Self::key(f);
            let (name, receiver, params) = self.shape(f)?;
            let mut ret = self.opt(&f.result)?;
            let mut args = String::new();
            let mut call = String::new();
            if f.kind.is_async() {
                ret = format!("std::task::Poll<{ret}>");
                args.push_str(", cx: &mut std::task::Context<'_>");
                call.push_str("cx, ");
            }
            arms.push_str(&format!("        {key:?} => {{\n"));
            if let Some(r) = &receiver {
                args.push_str(&format!(", this: &{r}"));
                arms.push_str(&format!(
                    "            let this: {r} = Wire::take(input)?;\n"
                ));
                call.push_str("&this, ");
            }
            for p in params {
                let n = ident(&p.name);
                let t = self.ty(&p.ty)?;
                args.push_str(&format!(", {n}: {t}"));
                arms.push_str(&format!("            let {n}: {t} = Wire::take(input)?;\n"));
                call.push_str(&format!("{n}, "));
            }
            trait_src.push_str(&format!("    fn {name}(&mut self{args}) -> {ret};\n"));
            arms.push_str(&format!(
                "            {}.put(&mut out);\n        }},\n",
                if f.kind.is_async() {
                    format!("block_on(|cx| handler.{name}({call}))")
                } else {
                    format!("handler.{name}({call})")
                }
            ));
        }
        for (r, key) in self.resources() {
            let snake = ident(&r);
            trait_src.push_str(&format!("    fn drop_{snake}(&mut self, this: {r});\n"));
            arms.push_str(&format!(
                "        {key:?} => handler.drop_{snake}(Wire::take(input)?),\n"
            ));
        }
        trait_src.push_str("}\n");
        self.out.push_str(&trait_src);
        writeln!(
            self.out,
            "pub fn dispatch<H: Handler>(handler: &mut H, mut frame: &[u8]) -> std::io::Result<Vec<u8>> {{\n\
             \x20   let input = &mut frame;\n\
             \x20   let mut out = Vec::new();\n\
             \x20   match String::take(input)?.as_str() {{\n{arms}\
             \x20       f => return Err(bad(format!(\"unknown function `{{f}}`\"))),\n\
             \x20   }}\n\
             \x20   if !input.is_empty() {{ return Err(bad(\"trailing bytes\".into())); }}\n\
             \x20   Ok(out)\n\
             }}"
        )?;
        Ok(())
    }

    fn client(&mut self, functions: &[&Function]) -> Result<()> {
        let mut src = String::from(
            "pub struct Client<T: Transport>(pub T);\n\
             impl<T: Transport> Client<T> {\n",
        );
        for f in functions {
            let key = Self::key(f);
            let (name, receiver, params) = self.shape(f)?;
            let ret = self.opt(&f.result)?;
            let mut args = String::new();
            let mut body = format!(
                "        let mut out = Vec::new();\n        String::from({key:?}).put(&mut out);\n"
            );
            if let Some(r) = &receiver {
                args.push_str(&format!(", this: &{r}"));
                body.push_str("        this.put(&mut out);\n");
            }
            for p in params {
                let n = ident(&p.name);
                args.push_str(&format!(", {n}: {}", self.ty(&p.ty)?));
                body.push_str(&format!("        {n}.put(&mut out);\n"));
            }
            src.push_str(&format!(
                "    pub fn {name}(&mut self{args}) -> std::io::Result<{ret}> {{\n{body}        \
                 let reply = self.0.call(out)?;\n        finish(&reply)\n    }}\n"
            ));
        }
        for (r, key) in self.resources() {
            src.push_str(&format!(
                "    pub fn drop_{}(&mut self, this: {r}) -> std::io::Result<()> {{\n        \
                 let mut out = Vec::new();\n        String::from({key:?}).put(&mut out);\n        \
                 this.put(&mut out);\n        let reply = self.0.call(out)?;\n        finish(&reply)\n    }}\n",
                ident(&r)
            ));
        }
        src.push_str("}\n");
        self.out.push_str(&src);
        Ok(())
    }
}
