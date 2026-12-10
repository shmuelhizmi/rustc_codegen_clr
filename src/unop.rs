use crate::assembly::MethodCompileCtx;

use cilly::cil_node::V1Node;

use cilly::cilnode::MethodKind;
use cilly::{call, ld_field, Type};
use cilly::{ClassRef, FieldDesc, Int, MethodRef};

use rustc_codegen_clr_type::r#type::get_type;

use rustc_codgen_clr_operand::handle_operand;
use rustc_middle::mir::Rvalue;
use rustc_middle::mir::{Operand, UnOp};
use rustc_middle::ty::{IntTy, TyKind, UintTy};
/// Implements an unary operation, such as negation.
pub fn unop<'tcx>(
    unnop: UnOp,
    operand: &Operand<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
    rvalue: &Rvalue<'tcx>,
) -> V1Node {
    let parrent_node = handle_operand(operand, ctx);
    // The operand's type as it is in this instance: in a generic function, or after inlining, it can be a type
    // parameter or `<Guard as Deref>::Target`, and every arm below asks what kind of type it is.
    let ty = ctx.monomorphize(operand.ty(&ctx.body().local_decls, ctx.tcx()));
    match unnop {
        UnOp::Neg => match ty.kind() {
            TyKind::Int(IntTy::I128) => {
                let mref = MethodRef::new(
                    ClassRef::int_128(ctx),
                    ctx.alloc_string("op_UnaryNegation"),
                    ctx.sig([Type::Int(Int::I128)], Type::Int(Int::I128)),
                    MethodKind::Static,
                    vec![].into(),
                );
                call!(ctx.alloc_methodref(mref), [parrent_node])
            }
            TyKind::Int(IntTy::I8) => V1Node::Neg(V1Node::ConvI8(parrent_node.into()).into()),
            TyKind::Int(IntTy::I16) => V1Node::Neg(V1Node::ConvI16(parrent_node.into()).into()),
            TyKind::Uint(UintTy::U128) => {
                let mref = MethodRef::new(
                    ClassRef::uint_128(ctx),
                    ctx.alloc_string("op_UnaryNegation"),
                    ctx.sig([Type::Int(Int::U128)], Type::Int(Int::U128)),
                    MethodKind::Static,
                    vec![].into(),
                );
                call!(ctx.alloc_methodref(mref), [parrent_node])
            }
            _ => V1Node::Neg(parrent_node.into()),
        },
        UnOp::Not => match ty.kind() {
            TyKind::Bool => V1Node::Eq(
                Box::new(V1Node::V2(ctx.alloc_node(false))),
                parrent_node.into(),
            ),
            TyKind::Uint(UintTy::U128) => {
                let mref = MethodRef::new(
                    ClassRef::uint_128(ctx),
                    ctx.alloc_string("op_OnesComplement"),
                    ctx.sig([Type::Int(Int::U128)], Type::Int(Int::U128)),
                    MethodKind::Static,
                    vec![].into(),
                );
                call!(ctx.alloc_methodref(mref), [parrent_node])
            }
            TyKind::Int(IntTy::I128) => {
                let mref = MethodRef::new(
                    ClassRef::int_128(ctx),
                    ctx.alloc_string("op_OnesComplement"),
                    ctx.sig([Type::Int(Int::I128)], Type::Int(Int::I128)),
                    MethodKind::Static,
                    vec![].into(),
                );
                call!(ctx.alloc_methodref(mref), [parrent_node])
            }
            _ => V1Node::Not(parrent_node.into()),
        },
        rustc_middle::mir::UnOp::PtrMetadata => {
            // What a pointer carries beside its address is decided by the last field of what it points to,
            // however deep: a `*const UnsafeCell<[i32]>` carries a length, as a `*const [i32]` does.
            let pointee = ty
                .builtin_deref(true)
                .expect("Non-ptr type in PtrMetadata.");
            let tail = ctx.tcx().struct_tail_for_codegen(
                pointee,
                rustc_middle::ty::TypingEnv::fully_monomorphized(),
            );
            match tail.kind() {
                TyKind::Slice(_) | TyKind::Str => {
                    let class = get_type(ty, ctx)
                        .as_class_ref()
                        .expect("Invalid pointer type");
                    let metadata = ctx.alloc_string(crate::METADATA);
                    ld_field!(
                        parrent_node,
                        ctx.alloc_field(FieldDesc::new(
                            class,
                            metadata,
                            cilly::Type::Int(cilly::Int::USize),
                        ))
                    )
                }
                TyKind::Dynamic(..) => {
                    let class = get_type(ty, ctx)
                        .as_class_ref()
                        .expect("Invalid pointer type");
                    let metadata = ctx.alloc_string(crate::METADATA);
                    let target = get_type(ctx.monomorphize(rvalue.ty(ctx.body(), ctx.tcx())), ctx);
                    ld_field!(
                        parrent_node,
                        ctx.alloc_field(FieldDesc::new(
                            class,
                            metadata,
                            cilly::Type::Int(cilly::Int::USize),
                        ))
                    )
                    .transmute_on_stack(Type::Int(Int::USize), target, ctx)
                }
                _ => V1Node::uninit_val(Type::Void, ctx),
            }
        }
    }
}
