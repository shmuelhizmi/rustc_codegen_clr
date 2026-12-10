use crate::{asm::MissingMethodPatcher, Assembly};

/// Unwinding is not implemented for .NET-less targets yet: a panic aborts (see `RUST_THROW` in `c_header.h`).
pub fn c_raise_exception(_: &mut Assembly, _: &mut MissingMethodPatcher) {}
/// See [`c_raise_exception`].
pub fn raise_exception(_: &mut Assembly, _: &mut MissingMethodPatcher) {}
