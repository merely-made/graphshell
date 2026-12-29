// Generated from tests/wit/conformance.wit by the golden test. Do not edit.
#[allow(dead_code, clippy::all)]
pub mod test {
    pub mod conformance {
        #[allow(dead_code, async_fn_in_trait, unused_imports, clippy::all)]
        pub mod shared {
            use super::super::super::_rt;
            #[repr(u8)]
            #[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
            pub enum Color {
                Red,
                Green,
                Blue,
            }
            impl ::core::fmt::Debug for Color {
                fn fmt(
                    &self,
                    f: &mut ::core::fmt::Formatter<'_>,
                ) -> ::core::fmt::Result {
                    match self {
                        Color::Red => f.debug_tuple("Color::Red").finish(),
                        Color::Green => f.debug_tuple("Color::Green").finish(),
                        Color::Blue => f.debug_tuple("Color::Blue").finish(),
                    }
                }
            }
            #[repr(C)]
            #[derive(Clone, Copy, PartialEq)]
            pub struct Numbers {
                pub a: i8,
                pub b: i16,
                pub c: i32,
                pub d: i64,
                pub e: u16,
                pub f: f32,
                pub g: f64,
                pub h: char,
            }
            impl ::core::fmt::Debug for Numbers {
                fn fmt(
                    &self,
                    f: &mut ::core::fmt::Formatter<'_>,
                ) -> ::core::fmt::Result {
                    f.debug_struct("Numbers")
                        .field("a", &self.a)
                        .field("b", &self.b)
                        .field("c", &self.c)
                        .field("d", &self.d)
                        .field("e", &self.e)
                        .field("f", &self.f)
                        .field("g", &self.g)
                        .field("h", &self.h)
                        .finish()
                }
            }
            use script_wire::*;
            impl Wire for Color {
                fn put(&self, out: &mut Vec<u8>) {
                    put_disc(out, *self as u32)
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(
                        match take_disc(input)? {
                            0 => Self::Red,
                            1 => Self::Green,
                            2 => Self::Blue,
                            d => return Err(bad(format!("unknown color case {d}"))),
                        },
                    )
                }
            }
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
            pub struct Perms(pub u64);
            impl Perms {
                pub const A: Self = Self(1 << 0);
                pub const B: Self = Self(1 << 1);
                pub const C: Self = Self(1 << 2);
                pub const D: Self = Self(1 << 3);
                pub const E: Self = Self(1 << 4);
                pub const F: Self = Self(1 << 5);
                pub const G: Self = Self(1 << 6);
                pub const H: Self = Self(1 << 7);
                pub const I: Self = Self(1 << 8);
                pub const J: Self = Self(1 << 9);
                pub fn contains(self, other: Self) -> bool {
                    self.0 & other.0 == other.0
                }
            }
            impl Wire for Perms {
                fn put(&self, out: &mut Vec<u8>) {
                    put_flags(out, self.0, 2)
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    take_flags(input, 10).map(Self)
                }
            }
            impl Wire for Numbers {
                fn put(&self, out: &mut Vec<u8>) {
                    self.a.put(out);
                    self.b.put(out);
                    self.c.put(out);
                    self.d.put(out);
                    self.e.put(out);
                    self.f.put(out);
                    self.g.put(out);
                    self.h.put(out);
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(Self {
                        a: Wire::take(input)?,
                        b: Wire::take(input)?,
                        c: Wire::take(input)?,
                        d: Wire::take(input)?,
                        e: Wire::take(input)?,
                        f: Wire::take(input)?,
                        g: Wire::take(input)?,
                        h: Wire::take(input)?,
                    })
                }
            }
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub struct Token(pub Vec<u8>);
            impl Wire for Token {
                fn put(&self, out: &mut Vec<u8>) {
                    self.0.put(out)
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(Self(Wire::take(input)?))
                }
            }
        }
        #[allow(dead_code, async_fn_in_trait, unused_imports, clippy::all)]
        pub mod values {
            use super::super::super::_rt;
            pub type Color = super::super::super::test::conformance::shared::Color;
            pub type Perms = super::super::super::test::conformance::shared::Perms;
            pub type Numbers = super::super::super::test::conformance::shared::Numbers;
            pub type Token = super::super::super::test::conformance::shared::Token;
            #[derive(Clone, PartialEq)]
            pub struct Point {
                pub x: u32,
                pub y: u64,
                pub type_: _rt::String,
                pub match_: bool,
            }
            impl ::core::fmt::Debug for Point {
                fn fmt(
                    &self,
                    f: &mut ::core::fmt::Formatter<'_>,
                ) -> ::core::fmt::Result {
                    f.debug_struct("Point")
                        .field("x", &self.x)
                        .field("y", &self.y)
                        .field("type", &self.type_)
                        .field("match", &self.match_)
                        .finish()
                }
            }
            #[derive(Clone, PartialEq)]
            pub enum Shape {
                Empty,
                Dot(Point),
                Bytes(_rt::Vec<u8>),
                Many(_rt::Vec<Point>),
                Named(_rt::String),
                Nested(::core::option::Option<::core::result::Result<u64, _rt::String>>),
                Painted(Color),
            }
            impl ::core::fmt::Debug for Shape {
                fn fmt(
                    &self,
                    f: &mut ::core::fmt::Formatter<'_>,
                ) -> ::core::fmt::Result {
                    match self {
                        Shape::Empty => f.debug_tuple("Shape::Empty").finish(),
                        Shape::Dot(e) => f.debug_tuple("Shape::Dot").field(e).finish(),
                        Shape::Bytes(e) => {
                            f.debug_tuple("Shape::Bytes").field(e).finish()
                        }
                        Shape::Many(e) => f.debug_tuple("Shape::Many").field(e).finish(),
                        Shape::Named(e) => {
                            f.debug_tuple("Shape::Named").field(e).finish()
                        }
                        Shape::Nested(e) => {
                            f.debug_tuple("Shape::Nested").field(e).finish()
                        }
                        Shape::Painted(e) => {
                            f.debug_tuple("Shape::Painted").field(e).finish()
                        }
                    }
                }
            }
            #[derive(PartialEq)]
            pub struct Bag {
                pub flag: bool,
                pub small: u8,
                pub shapes: _rt::Vec<Shape>,
                pub pair: (u32, _rt::String),
                pub triple: (u8, _rt::Vec<u8>, ::core::option::Option<u64>),
                pub maybe: ::core::option::Option<::core::option::Option<u8>>,
                pub outcome: ::core::result::Result<(), Shape>,
                pub ok_only: ::core::result::Result<Point, ()>,
                pub colors: _rt::Vec<Color>,
                pub perms: Perms,
                pub numbers: _rt::Vec<Numbers>,
                pub nine: (u8, u8, u8, u8, u8, u8, u8, u8, char),
                pub token: ::core::option::Option<Token>,
            }
            impl ::core::fmt::Debug for Bag {
                fn fmt(
                    &self,
                    f: &mut ::core::fmt::Formatter<'_>,
                ) -> ::core::fmt::Result {
                    f.debug_struct("Bag")
                        .field("flag", &self.flag)
                        .field("small", &self.small)
                        .field("shapes", &self.shapes)
                        .field("pair", &self.pair)
                        .field("triple", &self.triple)
                        .field("maybe", &self.maybe)
                        .field("outcome", &self.outcome)
                        .field("ok-only", &self.ok_only)
                        .field("colors", &self.colors)
                        .field("perms", &self.perms)
                        .field("numbers", &self.numbers)
                        .field("nine", &self.nine)
                        .field("token", &self.token)
                        .finish()
                }
            }
            use script_wire::*;
            impl Wire for Point {
                fn put(&self, out: &mut Vec<u8>) {
                    self.x.put(out);
                    self.y.put(out);
                    self.type_.put(out);
                    self.match_.put(out);
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(Self {
                        x: Wire::take(input)?,
                        y: Wire::take(input)?,
                        type_: Wire::take(input)?,
                        match_: Wire::take(input)?,
                    })
                }
            }
            impl Wire for Shape {
                fn put(&self, out: &mut Vec<u8>) {
                    match self {
                        Self::Empty => put_disc(out, 0),
                        Self::Dot(v) => {
                            put_disc(out, 1);
                            v.put(out)
                        }
                        Self::Bytes(v) => {
                            put_disc(out, 2);
                            v.put(out)
                        }
                        Self::Many(v) => {
                            put_disc(out, 3);
                            v.put(out)
                        }
                        Self::Named(v) => {
                            put_disc(out, 4);
                            v.put(out)
                        }
                        Self::Nested(v) => {
                            put_disc(out, 5);
                            v.put(out)
                        }
                        Self::Painted(v) => {
                            put_disc(out, 6);
                            v.put(out)
                        }
                    }
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(
                        match take_disc(input)? {
                            0 => Self::Empty,
                            1 => Self::Dot(Wire::take(input)?),
                            2 => Self::Bytes(Wire::take(input)?),
                            3 => Self::Many(Wire::take(input)?),
                            4 => Self::Named(Wire::take(input)?),
                            5 => Self::Nested(Wire::take(input)?),
                            6 => Self::Painted(Wire::take(input)?),
                            d => return Err(bad(format!("unknown shape case {d}"))),
                        },
                    )
                }
            }
            impl Wire for Bag {
                fn put(&self, out: &mut Vec<u8>) {
                    self.flag.put(out);
                    self.small.put(out);
                    self.shapes.put(out);
                    self.pair.put(out);
                    self.triple.put(out);
                    self.maybe.put(out);
                    self.outcome.put(out);
                    self.ok_only.put(out);
                    self.colors.put(out);
                    self.perms.put(out);
                    self.numbers.put(out);
                    self.nine.put(out);
                    self.token.put(out);
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(Self {
                        flag: Wire::take(input)?,
                        small: Wire::take(input)?,
                        shapes: Wire::take(input)?,
                        pair: Wire::take(input)?,
                        triple: Wire::take(input)?,
                        maybe: Wire::take(input)?,
                        outcome: Wire::take(input)?,
                        ok_only: Wire::take(input)?,
                        colors: Wire::take(input)?,
                        perms: Wire::take(input)?,
                        numbers: Wire::take(input)?,
                        nine: Wire::take(input)?,
                        token: Wire::take(input)?,
                    })
                }
            }
            #[derive(Clone, Debug, PartialEq, Eq)]
            pub struct Handle(pub Vec<u8>);
            impl Wire for Handle {
                fn put(&self, out: &mut Vec<u8>) {
                    self.0.put(out)
                }
                fn take(input: &mut &[u8]) -> std::io::Result<Self> {
                    Ok(Self(Wire::take(input)?))
                }
            }
            pub trait Handler {
                fn handle_new(&mut self, seed: u32) -> Handle;
                fn handle_make(&mut self, name: String) -> Handle;
                fn handle_type(&mut self, this: &Handle, match_: u32) -> u32;
                fn echo(&mut self, value: Bag) -> Bag;
                fn later(
                    &mut self,
                    cx: &mut std::task::Context<'_>,
                    value: &String,
                ) -> std::task::Poll<String>;
                fn type_(&mut self, loop_: u32) -> Result<Handle, Shape>;
                fn drop_handle(&mut self, this: Handle);
            }
            pub fn dispatch<H: Handler>(
                handler: &mut H,
                mut frame: &[u8],
            ) -> std::io::Result<Vec<u8>> {
                let input = &mut frame;
                let mut out = Vec::new();
                match String::take(input)?.as_str() {
                    "handle" => {
                        let seed: u32 = Wire::take(input)?;
                        finish::<()>(input)?;
                        handler.handle_new(seed).put(&mut out);
                    }
                    "handle.make" => {
                        let name: String = Wire::take(input)?;
                        finish::<()>(input)?;
                        handler.handle_make(name).put(&mut out);
                    }
                    "handle.type" => {
                        let this: Handle = Wire::take(input)?;
                        let match_: u32 = Wire::take(input)?;
                        finish::<()>(input)?;
                        handler.handle_type(&this, match_).put(&mut out);
                    }
                    "echo" => {
                        let value: Bag = Wire::take(input)?;
                        finish::<()>(input)?;
                        handler.echo(value).put(&mut out);
                    }
                    "later" => {
                        let value: String = Wire::take(input)?;
                        finish::<()>(input)?;
                        block_on(|cx| handler.later(cx, &value)).put(&mut out);
                    }
                    "type" => {
                        let loop_: u32 = Wire::take(input)?;
                        finish::<()>(input)?;
                        handler.type_(loop_).put(&mut out);
                    }
                    "[drop]handle" => handler.drop_handle(finish(input)?),
                    f => return Err(bad(format!("unknown function `{f}`"))),
                }
                Ok(out)
            }
            pub struct Client<T: Transport>(pub T);
            impl<T: Transport> Client<T> {
                pub fn handle_new(&mut self, seed: u32) -> std::io::Result<Handle> {
                    let mut out = Vec::new();
                    String::from("handle").put(&mut out);
                    seed.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn handle_make(&mut self, name: String) -> std::io::Result<Handle> {
                    let mut out = Vec::new();
                    String::from("handle.make").put(&mut out);
                    name.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn handle_type(
                    &mut self,
                    this: &Handle,
                    match_: u32,
                ) -> std::io::Result<u32> {
                    let mut out = Vec::new();
                    String::from("handle.type").put(&mut out);
                    this.put(&mut out);
                    match_.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn echo(&mut self, value: Bag) -> std::io::Result<Bag> {
                    let mut out = Vec::new();
                    String::from("echo").put(&mut out);
                    value.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn later(&mut self, value: String) -> std::io::Result<String> {
                    let mut out = Vec::new();
                    String::from("later").put(&mut out);
                    value.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn type_(
                    &mut self,
                    loop_: u32,
                ) -> std::io::Result<Result<Handle, Shape>> {
                    let mut out = Vec::new();
                    String::from("type").put(&mut out);
                    loop_.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
                pub fn drop_handle(&mut self, this: Handle) -> std::io::Result<()> {
                    let mut out = Vec::new();
                    String::from("[drop]handle").put(&mut out);
                    this.put(&mut out);
                    let reply = self.0.call(out)?;
                    finish(&reply)
                }
            }
        }
    }
}
mod _rt {
    #![allow(dead_code, unused_imports, clippy::all)]
    use core::fmt;
    use core::marker;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
    pub use alloc_crate::string::String;
    pub use alloc_crate::vec::Vec;
    extern crate alloc as alloc_crate;
}
