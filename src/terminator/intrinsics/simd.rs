//! C mode: a vector intrinsic is a call to the function of its own name, which `cilly` writes for the types the
//! call has (`cilly::builtins::simd::elementwise`).
use crate::assembly::MethodCompileCtx;
use cilly::{call, cil_node::V1Node, cil_root::V1Root, Type};
use rustc_codegen_clr_place::place_set;
use rustc_codegen_clr_type::GetTypeExt;
use rustc_codgen_clr_operand::handle_operand;
use rustc_middle::mir::{Operand, Place};
use rustc_span::Spanned;

/// Calls the vector function `name` with `args`, and stores what it returns in `destination`.
pub fn call<'tcx>(
    name: &str,
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> V1Root {
    let inputs: Vec<Type> = args
        .iter()
        .map(|arg| {
            let ty = ctx.monomorphize(arg.node.ty(ctx.body(), ctx.tcx()));
            ctx.type_from_cache(ty)
        })
        .collect();
    let output = ctx.monomorphize(destination.ty(ctx.body(), ctx.tcx()).ty);
    let output = ctx.type_from_cache(output);
    let operands: Vec<V1Node> = args
        .iter()
        .map(|arg| handle_operand(&arg.node, ctx))
        .collect();
    let name = ctx.alloc_string(name);
    let main_module = ctx.main_module();
    let main_module = ctx[*main_module].clone();
    let function = main_module.static_mref(&inputs, output, name, ctx);
    place_set(destination, call!(function, operands), ctx)
}
