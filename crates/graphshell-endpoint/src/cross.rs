/// Structural conversion between a native value and a component binding.
pub trait Cross<T> {
    fn cross(self) -> T;
}

macro_rules! alike {
    ($($t:ty),* $(,)?) => {$(
        impl Cross<$t> for $t {
            fn cross(self) -> $t {
                self
            }
        }
    )*};
}

alike!(
    (),
    bool,
    u8,
    i8,
    u16,
    i16,
    u32,
    i32,
    u64,
    i64,
    f32,
    f64,
    char,
    String
);

impl<A: Cross<B>, B> Cross<Vec<B>> for Vec<A> {
    fn cross(self) -> Vec<B> {
        self.into_iter().map(Cross::cross).collect()
    }
}

impl<A: Cross<B>, B> Cross<Option<B>> for Option<A> {
    fn cross(self) -> Option<B> {
        self.map(Cross::cross)
    }
}

impl<A: Cross<B>, B, E: Cross<F>, F> Cross<Result<B, F>> for Result<A, E> {
    fn cross(self) -> Result<B, F> {
        match self {
            Ok(value) => Ok(value.cross()),
            Err(error) => Err(error.cross()),
        }
    }
}

impl<A: Cross<C>, B: Cross<D>, C, D> Cross<(C, D)> for (A, B) {
    fn cross(self) -> (C, D) {
        (self.0.cross(), self.1.cross())
    }
}
