//! The builtins of a C program whose crates are each compiled on their own.
//!
//! Such an assembly holds one crate. The functions the backend's own lowering calls are generated into it as
//! functions no other object sees; every other function it does not define is another object's, and is declared.
use super::alias::call_alias;
use crate::{
    asm::MissingMethodPatcher, cilnode::MethodKind, Assembly, BasicBlock, CILRoot, Const, Int,
    MethodImpl, Type,
};
use fxhash::{FxHashMap, FxHashSet};

crate::config!(NO_UNWIND, bool, false);

/// A builtin that does nothing and returns `value` (or nothing).
fn constant(value: Option<Const>) -> impl Fn(crate::Interned<crate::MethodRef>, &mut Assembly) -> MethodImpl
{
    move |_, asm: &mut Assembly| {
        let ret = match value.clone() {
            Some(value) => {
                let value = asm.alloc_node(value);
                asm.alloc_root(CILRoot::Ret(value))
            }
            None => asm.alloc_root(CILRoot::VoidRet),
        };
        MethodImpl::MethodBody {
            blocks: vec![BasicBlock::new(vec![ret], 0, None)],
            locals: vec![],
        }
    }
}

/// Makes `asm`, which holds one crate, complete enough to be compiled: generates the builtins it calls and
/// declares what it only names.
pub fn finish(asm: &mut Assembly) {
    assert!(asm.is_unit(), "only an assembly compiled on its own is finished on its own");
    let mut overrides: MissingMethodPatcher = FxHashMap::default();
    // `fork` and `pthread_atfork` are the C library's own: a program that runs another with a changed PATH, or
    // with a step of its own before the other starts, forks.
    for (name, value) in [("_Unwind_DeleteException", None), ("argc_argv_init", None)] {
        overrides.insert(asm.alloc_string(name), Box::new(constant(value)));
    }
    if *NO_UNWIND {
        super::insert_exeception_stub(asm, &mut overrides);
    } else {
        super::insert_exception(asm, &mut overrides);
    }
    // A thread starts in the wrapper that runs the initialisers of the thread-locals first.
    let void_ptr = asm.nptr(Type::Void);
    let sig = asm.sig([void_ptr, void_ptr, void_ptr, void_ptr], Type::Int(Int::I32));
    let main_module = asm.main_module();
    let wrapper =
        asm.new_methodref(*main_module, "pthread_create_wrapper", sig, MethodKind::Static, []);
    let wrapper = asm[wrapper].clone();
    call_alias(&mut overrides, asm, "pthread_create", wrapper);
    super::unwind::c_raise_exception(asm, &mut overrides);
    super::select::generate_int_selects(asm, &mut overrides);
    super::insert_swap_at_generic(asm, &mut overrides);
    super::insert_bounds_check(asm, &mut overrides);
    super::unaligned_read(asm, &mut overrides);
    super::casts::insert_casts(asm, &mut overrides);
    super::rust_assert(asm, &mut overrides);
    super::int128::generate_int128_ops(asm, &mut overrides, true);
    super::int128::i128_mul_ovf_check(asm, &mut overrides);
    super::int128::u128_mul_ovf_check(asm, &mut overrides);
    super::f16::generate_f16_ops(asm, &mut overrides, true);
    super::atomics::generate_all_atomics(asm, &mut overrides);
    super::transmute(asm, &mut overrides);
    super::create_slice(asm, &mut overrides);
    super::store_fat_ptr(asm, &mut overrides);
    super::ovf_check_tuple(asm, &mut overrides);
    super::uninit_val(asm, &mut overrides);
    super::math::bitreverse(asm, &mut overrides);
    super::simd::elementwise(asm, &mut overrides);
    // A builtin may call another, which the second pass generates.
    let (externs, modifies_errno) = (FxHashMap::default(), FxHashSet::default());
    asm.patch_missing_methods(&externs, &modifies_errno, &overrides);
    asm.patch_missing_methods(&externs, &modifies_errno, &overrides);
    for name in [
        "__rust_alloc_error_handler_should_panic",
        "__rust_no_alloc_shim_is_unstable",
    ] {
        asm.add_static(Type::Int(Int::U8), name, false, main_module, None, false);
    }
    // The type the 128-bit floats are held in.
    let (float128, low, high) = (
        asm.alloc_string("f128"),
        asm.alloc_string("low"),
        asm.alloc_string("high"),
    );
    let _ = asm.class_def(crate::ClassDef::new(
        float128,
        true,
        0,
        None,
        vec![
            (Type::Int(Int::U64), low, Some(0)),
            (Type::Int(Int::U64), high, Some(8)),
        ],
        vec![],
        crate::Access::Public,
        std::num::NonZeroU32::new(16),
        std::num::NonZeroU32::new(16),
        true,
    ));
    // The types no function of the crate uses are not this object's to define.
    asm.eliminate_dead_types();
    asm.fix_aligement();
}
