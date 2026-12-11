//! Assertions the compiler puts in: an index within bounds, arithmetic that does not overflow, a divisor that is
//! not zero. One that fails panics as it does everywhere: through the function the standard library has for it,
//! so the message, the place and the panic hook are the usual ones, and the panic can be caught.
use crate::assembly::MethodCompileCtx;
use cilly::{
    call, cil_root::V1Root, cil_tree::CILTree, cilnode::MethodKind, MethodRef, Type,
};
use rustc_codegen_clr_call::CallInfo;
use rustc_codegen_clr_ctx::function_name;
use rustc_codgen_clr_operand::handle_operand;
use rustc_hir::attrs::lang_items::LangItem;
use rustc_middle::{
    mir::{AssertKind, BasicBlock, Operand, SourceInfo},
    ty::Instance,
};

/// What is asserted: `cond` is `expected`, or the program panics with `msg`.
pub(super) struct Assertion<'a, 'tcx> {
    pub cond: &'a Operand<'tcx>,
    pub expected: bool,
    pub msg: &'a AssertKind<Operand<'tcx>>,
}
pub(super) fn assert<'tcx>(
    assertion: &Assertion<'_, 'tcx>,
    target: BasicBlock,
    source_info: SourceInfo,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Vec<CILTree> {
    let passed = V1Root::GoTo {
        target: target.as_u32(),
        sub_target: 0,
    };
    // Negation has no checked form, only this assertion: without overflow checks it always holds.
    if matches!(assertion.msg, AssertKind::OverflowNeg(_)) && !ctx.tcx().sess.overflow_checks() {
        return vec![passed.into()];
    }
    let cond = handle_operand(assertion.cond, ctx);
    let holds = if assertion.expected {
        V1Root::BTrue {
            target: target.as_u32(),
            sub_target: 0,
            cond,
        }
    } else {
        V1Root::BFalse {
            target: target.as_u32(),
            sub_target: 0,
            cond,
        }
    };
    let (lang_item, operands): (LangItem, Vec<&Operand<'tcx>>) = match assertion.msg {
        AssertKind::BoundsCheck { len, index } => (LangItem::PanicBoundsCheck, vec![index, len]),
        AssertKind::MisalignedPointerDereference { required, found } => (
            LangItem::PanicMisalignedPointerDereference,
            vec![required, found],
        ),
        AssertKind::InvalidEnumConstruction(source) => {
            (LangItem::PanicInvalidEnumConstruction, vec![source])
        }
        other => (other.panic_function(), vec![]),
    };
    let mut args: Vec<_> = operands
        .into_iter()
        .map(|operand| handle_operand(operand, ctx))
        .collect();
    // Each of these functions is `#[track_caller]`: the place of the assertion is its last argument.
    args.push(crate::caller_location::of_call(source_info, ctx));
    let tcx = ctx.tcx();
    let instance = Instance::mono(tcx, tcx.require_lang_item(lang_item, source_info.span));
    let sig = CallInfo::sig_from_instance_(instance, ctx).sig().clone();
    let returns_nothing = *sig.output() == Type::Void;
    let panic = MethodRef::new(
        *ctx.main_module(),
        ctx.alloc_string(function_name(tcx.symbol_name(instance))),
        ctx.alloc_sig(sig),
        MethodKind::Static,
        vec![].into(),
    );
    let panic = ctx.alloc_methodref(panic);
    let panic = if returns_nothing {
        V1Root::Call {
            site: panic,
            args: args.into(),
        }
    } else {
        V1Root::Pop {
            tree: call!(panic, args),
        }
    };
    vec![
        holds.into(),
        panic.into(),
        V1Root::throw("A failed assertion returned.", ctx).into(),
    ]
}
