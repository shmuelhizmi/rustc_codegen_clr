use crate::assembly::MethodCompileCtx;
use cilly::{
    cil_node::V1Node, cil_root::V1Root, conv_isize, conv_usize, Int, IntoAsmIndex, Type,
};
use rustc_codegen_clr_place::place_set;
use rustc_codegen_clr_type::GetTypeExt;
use rustc_codgen_clr_operand::handle_operand;
use rustc_middle::{
    mir::{Operand, Place},
    ty::Instance,
};
use rustc_span::Spanned;
pub fn arith_offset<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    call_instance: Instance<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> V1Root {
    let tpe = ctx.monomorphize(
        call_instance.args[0]
            .as_type()
            .expect("arith_offset works only on types!"),
    );
    let tpe = ctx.type_from_cache(tpe);

    place_set(
        destination,
        handle_operand(&args[0].node, ctx)
            + handle_operand(&args[1].node, ctx)
                * conv_isize!(V1Node::V2(ctx.size_of(tpe).into_idx(ctx))),
        ctx,
    )
}
pub fn ptr_offset_from_unsigned<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    call_instance: Instance<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> V1Root {
    debug_assert_eq!(
        args.len(),
        2,
        "The intrinsic `ptr_offset_from_unsigned` MUST take in exactly 2 arguments!"
    );
    let ty = ctx.monomorphize(
        call_instance.args[0]
            .as_type()
            .expect("ptr_offset_from_unsigned works only on types!"),
    );
    let tpe = ctx.type_from_cache(ty);
    // This is UB, so we can do whatever.
    if ctx.layout_of(ty).is_zst() {
        return V1Root::throw(
            &format!("ptr_offset_from_unsigned called with zst type:{ty}"),
            ctx,
        );
    }
    place_set(
        destination,
        // The two addresses are subtracted as numbers. As pointer arithmetic the result would be a pointer
        // that holds the distance, far outside the object: a C compiler may take such a pointer to be valid,
        // so never null, and conclude that the distance is never zero.
        V1Node::DivUn(
            (conv_usize!(handle_operand(&args[0].node, ctx))
                - conv_usize!(handle_operand(&args[1].node, ctx)))
            .into(),
            conv_usize!(V1Node::V2(ctx.size_of(tpe).into_idx(ctx))).into(),
        ),
        ctx,
    )
}
pub fn ptr_offset_from<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    call_instance: Instance<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> V1Root {
    debug_assert_eq!(
        args.len(),
        2,
        "The intrinsic `ptr_offset_from` MUST take in exactly 1 argument!"
    );
    let ty = ctx.monomorphize(
        call_instance.args[0]
            .as_type()
            .expect("needs_drop works only on types!"),
    );
    // This is UB, so we can do whatever.
    if ctx.layout_of(ty).is_zst() {
        return V1Root::throw(&format!("ptr_offset_from called with zst type:{ty}"), ctx);
    }
    let tpe = ctx.type_from_cache(ty);

    place_set(
        destination,
        // As numbers, for the reason `ptr_offset_from_unsigned` gives.
        V1Node::Div(
            (conv_isize!(handle_operand(&args[0].node, ctx))
                - conv_isize!(handle_operand(&args[1].node, ctx)))
            .into(),
            conv_isize!(V1Node::V2(ctx.size_of(tpe).into_idx(ctx))).into(),
        ),
        ctx,
    )
}
