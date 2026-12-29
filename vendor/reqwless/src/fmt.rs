#![macro_use]
#![allow(unused_macros)]
#![allow(dead_code)]

macro_rules! trace {
    ($s:literal $(, $x:expr)* $(,)?) => {
        { $( let _ = &$x; )* }
    };
}

macro_rules! debug {
    ($s:literal $(, $x:expr)* $(,)?) => {
        { $( let _ = &$x; )* }
    };
}

macro_rules! info {
    ($s:literal $(, $x:expr)* $(,)?) => {
        { $( let _ = &$x; )* }
    };
}

macro_rules! warn {
    ($s:literal $(, $x:expr)* $(,)?) => {
        { $( let _ = &$x; )* }
    };
}

macro_rules! error {
    ($s:literal $(, $x:expr)* $(,)?) => {
        { $( let _ = &$x; )* }
    };
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct NoneError;

pub trait Try {
    type Ok;
    type Error;
    fn into_result(self) -> Result<Self::Ok, Self::Error>;
}

impl<T> Try for Option<T> {
    type Ok = T;
    type Error = NoneError;

    #[inline]
    fn into_result(self) -> Result<T, NoneError> {
        self.ok_or(NoneError)
    }
}

impl<T, E> Try for Result<T, E> {
    type Ok = T;
    type Error = E;

    #[inline]
    fn into_result(self) -> Self {
        self
    }
}
