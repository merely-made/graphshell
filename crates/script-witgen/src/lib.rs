//! Adapters over existing Rust bindings. The upstream backend owns the data.
mod cross;
mod wire;

use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use heck::{ToSnakeCase, ToUpperCamelCase};
use wit_bindgen_core::wit_parser::{
    self, Function, FunctionKind, Handle, InterfaceId, PackageId, Resolve, Type, TypeDefKind,
    TypeId,
};
use wit_bindgen_rust::to_rust_ident as ident;

pub use cross::generate_cross;
pub use wire::{adapters, generate_rpc, generate_wire};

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

struct Gen<'a> {
    resolve: &'a Resolve,
    current: InterfaceId,
    out: String,
}

impl Gen<'_> {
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
                    return Ok(type_name(name));
                }
                self.anon(&def.kind)?
            },
            other => bail!("unsupported type {other:?}"),
        })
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
                type_name(def.name.as_deref().context("unnamed resource")?)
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
            | TypeDefKind::Stream(_)) => {
                self.anon(kind)?;
            },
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
                for field in &r.fields {
                    self.ty(&field.ty)?;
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
            TypeDefKind::Variant(v) => self.variant_codec(out, &rust, name, v)?,
            TypeDefKind::Enum(e) => {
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

    fn variant_codec(
        &self,
        out: &mut String,
        rust: &str,
        name: &str,
        v: &wit_parser::Variant,
    ) -> Result<()> {
        for case in &v.cases {
            self.opt(&case.ty)?;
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
                Some(_) => writeln!(out, "            {i} => Self::{case}(Wire::take(input)?),")?,
                None => writeln!(out, "            {i} => Self::{case},")?,
            }
        }
        writeln!(
            out,
            "            d => return Err(bad(format!(\"unknown {name} case {{d}}\"))),\n        }})\n    }}\n}}"
        )?;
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
                // A pending call may be polled again. Keep its decoded arguments
                // in the dispatch frame instead of moving them into the first poll.
                let borrow = if f.kind.is_async() { "&" } else { "" };
                args.push_str(&format!(", {n}: {borrow}{t}"));
                arms.push_str(&format!("            let {n}: {t} = Wire::take(input)?;\n"));
                call.push_str(&format!("{borrow}{n}, "));
            }
            trait_src.push_str(&format!("    fn {name}(&mut self{args}) -> {ret};\n"));
            arms.push_str(&format!(
                "            finish::<()>(input)?;\n            {}.put(&mut out);\n        }},\n",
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
                "        {key:?} => handler.drop_{snake}(finish(input)?),\n"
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
