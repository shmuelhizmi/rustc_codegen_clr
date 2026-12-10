use crate::assembly::MethodCompileCtx;
use cilly::{
    cil_node::V1Node,
    cil_root::V1Root,
    ld_field, Const, Type, {FieldDesc, Int},
};
use rustc_codegen_clr_place::place_set;
use rustc_codegen_clr_type::{
    utilis::pointer_to_is_fat,
    GetTypeExt,
};
use rustc_codgen_clr_operand::operand_address;
use rustc_middle::{
    mir::{Operand, Place},
    ty::{Instance, Ty, TyKind},
};
use rustc_span::Spanned;
pub fn is_val_statically_known<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> V1Root {
    debug_assert_eq!(
        args.len(),
        1,
        "The intrinsic `is_val_statically_known` MUST take in exactly 1 argument!"
    );
    // assert_eq!(args.len(),1,"The intrinsic `unlikely` MUST take in exactly 1 argument!");
    place_set(destination, V1Node::V2(ctx.alloc_node(false)), ctx)
}
/// The metadata of the pointer the operand `ptr` holds, if a pointer to `pointee` has any.
fn metadata_of<'tcx>(
    ptr: &Operand<'tcx>,
    pointee: Ty<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<V1Node> {
    if !pointer_to_is_fat(pointee, ctx.tcx(), ctx.instance()) {
        return None;
    }
    let ptr_ty = ctx.monomorphize(ptr.ty(ctx.body(), ctx.tcx()));
    let fat = ctx.type_from_cache(ptr_ty).as_class_ref().unwrap();
    let descriptor = FieldDesc::new(
        fat,
        ctx.alloc_string(crate::METADATA),
        Type::Int(Int::USize),
    );
    let addr = operand_address(ptr, ctx);
    Some(ld_field!(addr, ctx.alloc_field(descriptor)))
}
fn usize_const(value: u64, ctx: &mut MethodCompileCtx<'_, '_>) -> V1Node {
    V1Node::V2(ctx.alloc_node(Const::USize(value)))
}
/// The size and the alignment of a value of type `ty` whose pointer carries the metadata `info`: constants for a
/// sized type, read from the vtable for a trait object, counted for a slice, and for a type with an unsized last
/// field the sum the compiler's own backends compute.
fn size_and_align_of_dst<'tcx>(
    ty: Ty<'tcx>,
    info: Option<&V1Node>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> (V1Node, V1Node) {
    let layout = ctx.layout_of(ty);
    if layout.is_sized() {
        return (
            usize_const(layout.size.bytes(), ctx),
            usize_const(layout.align.bytes(), ctx),
        );
    }
    match ty.kind() {
        TyKind::Dynamic(..) => {
            let vtable = info.expect("a trait object without a vtable").clone();
            let word = u64::from(ctx.tcx().data_layout.pointer_size().bytes_usize() as u32);
            let entry = |index: usize, ctx: &mut MethodCompileCtx<'tcx, '_>| V1Node::LDIndUSize {
                ptr: Box::new(
                    (vtable.clone() + usize_const(word * index as u64, ctx))
                        .cast_ptr(ctx.nptr(Type::Int(Int::USize))),
                ),
            };
            (
                entry(rustc_middle::ty::COMMON_VTABLE_ENTRIES_SIZE, ctx),
                entry(rustc_middle::ty::COMMON_VTABLE_ENTRIES_ALIGN, ctx),
            )
        }
        TyKind::Slice(_) | TyKind::Str => {
            let unit = layout.field(ctx, 0);
            let count = info.expect("a slice without a length").clone();
            (
                count * usize_const(unit.size.bytes(), ctx),
                usize_const(unit.align.bytes(), ctx),
            )
        }
        TyKind::Foreign(_) => (
            usize_const(layout.size.bytes(), ctx),
            usize_const(layout.align.bytes(), ctx),
        ),
        TyKind::Adt(..) | TyKind::Tuple(..) => {
            let last = layout.fields.count() - 1;
            let offset = layout.fields.offset(last).bytes();
            let sized_align = layout.align.bytes();
            let field_ty = layout.field(ctx, last).ty;
            let (unsized_size, unsized_align) = size_and_align_of_dst(field_ty, info, ctx);
            // Alignments are powers of two, so `a - 1` is a mask, the larger mask is the union of two and the
            // smaller one their intersection.
            let one = usize_const(1, ctx);
            let mut unsized_mask = V1Node::Sub(Box::new(unsized_align), Box::new(one.clone()));
            let packed = match ty.kind() {
                TyKind::Adt(def, _) => def.repr().pack,
                _ => None,
            };
            if let Some(packed) = packed {
                unsized_mask = V1Node::And(
                    Box::new(unsized_mask),
                    Box::new(usize_const(packed.bytes() - 1, ctx)),
                );
            }
            let mask = V1Node::Or(
                Box::new(usize_const(sized_align - 1, ctx)),
                Box::new(unsized_mask),
            );
            let unrounded = usize_const(offset, ctx) + unsized_size + mask.clone();
            let size = V1Node::And(
                Box::new(unrounded),
                Box::new(V1Node::Not(Box::new(mask.clone()))),
            );
            (size, mask + one)
        }
        _ => panic!("size_and_align_of_dst: {ty} not supported"),
    }
}
/// The type argument of an intrinsic that takes a pointer to a value of it.
fn pointee_argument<'tcx>(
    call_instance: Instance<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Ty<'tcx> {
    ctx.monomorphize(
        call_instance.args[0]
            .as_type()
            .expect("the intrinsic takes a type"),
    )
}
pub fn size_of_val<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
    call_instance: Instance<'tcx>,
) -> V1Root {
    let pointee = pointee_argument(call_instance, ctx);
    let info = metadata_of(&args[0].node, pointee, ctx);
    let (size, _) = size_and_align_of_dst(pointee, info.as_ref(), ctx);
    place_set(destination, size, ctx)
}
pub fn align_of_val<'tcx>(
    args: &[Spanned<Operand<'tcx>>],
    destination: &Place<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
    call_instance: Instance<'tcx>,
) -> V1Root {
    let pointee = pointee_argument(call_instance, ctx);
    let info = metadata_of(&args[0].node, pointee, ctx);
    let (_, align) = size_and_align_of_dst(pointee, info.as_ref(), ctx);
    place_set(destination, align, ctx)
}
