use sceno::{InstanceId, SourceIx, SpaceId};

pub trait Convert<T> {
    fn convert(self) -> Result<T, String>;
}

macro_rules! alike {
    ($($t:ty),* $(,)?) => {$(
        impl Convert<$t> for $t {
            fn convert(self) -> Result<$t, String> {
                Ok(self)
            }
        }
    )*};
}

alike!(bool, u8, i8, u16, i16, u32, i32, u64, i64, f32, f64, String);

impl<A: Convert<B>, B> Convert<Vec<B>> for Vec<A> {
    fn convert(self) -> Result<Vec<B>, String> {
        self.into_iter().map(Convert::convert).collect()
    }
}

impl<A: Convert<B>, B> Convert<Option<B>> for Option<A> {
    fn convert(self) -> Result<Option<B>, String> {
        self.map(Convert::convert).transpose()
    }
}

impl<A: Convert<C>, B: Convert<D>, C, D> Convert<(C, D)> for (A, B) {
    fn convert(self) -> Result<(C, D), String> {
        Ok((self.0.convert()?, self.1.convert()?))
    }
}

impl Convert<u64> for usize {
    fn convert(self) -> Result<u64, String> {
        u64::try_from(self).map_err(|e| e.to_string())
    }
}

impl Convert<usize> for u64 {
    fn convert(self) -> Result<usize, String> {
        usize::try_from(self).map_err(|e| e.to_string())
    }
}

macro_rules! newtype {
    ($($domain:ty = $bare:ty),* $(,)?) => {$(
        impl $crate::values::Convert<$bare> for $domain {
            fn convert(self) -> Result<$bare, String> {
                Ok(self.0)
            }
        }
        impl $crate::values::Convert<$domain> for $bare {
            fn convert(self) -> Result<$domain, String> {
                type Domain = $domain;
                Ok(Domain { 0: self })
            }
        }
    )*};
}

newtype!(InstanceId = u32, SourceIx = u32, SpaceId = u32);

macro_rules! record {
    ($wit:ty = $domain:ty { $($field:ident),* $(,)? }) => {
        impl $crate::values::Convert<$wit> for $domain {
            fn convert(self) -> Result<$wit, String> {
                type Domain = $domain;
                type Wit = $wit;
                let Domain { $($field),* } = self;
                Ok(Wit { $($field: $crate::values::Convert::convert($field)?),* })
            }
        }
        impl $crate::values::Convert<$domain> for $wit {
            fn convert(self) -> Result<$domain, String> {
                type Domain = $domain;
                type Wit = $wit;
                let Wit { $($field),* } = self;
                Ok(Domain { $($field: $crate::values::Convert::convert($field)?),* })
            }
        }
    };
}

macro_rules! cases {
    ($wit:ty = $domain:ty { $($bare:ident),* $(; $($full:ident),*)? }) => {
        impl $crate::values::Convert<$wit> for $domain {
            fn convert(self) -> Result<$wit, String> {
                type Domain = $domain;
                type Wit = $wit;
                Ok(match self {
                    $(Domain::$bare => Wit::$bare,)*
                    $($(Domain::$full(v) => Wit::$full($crate::values::Convert::convert(v)?),)*)?
                })
            }
        }
        impl $crate::values::Convert<$domain> for $wit {
            fn convert(self) -> Result<$domain, String> {
                type Domain = $domain;
                type Wit = $wit;
                Ok(match self {
                    $(Wit::$bare => Domain::$bare,)*
                    $($(Wit::$full(v) => Domain::$full($crate::values::Convert::convert(v)?),)*)?
                })
            }
        }
    };
}

pub(super) use {cases, newtype, record};
