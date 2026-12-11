//! Inline assembly. None of it is translated. The instructions that ask the processor what it can do are answered
//! instead of run: every register they fill reads zero, which says a processor with no optional feature. A crate
//! that asks before it uses vector instructions then takes its plain code.
use crate::assembly::MethodCompileCtx;
use cilly::{cil_node::V1Node, cil_root::V1Root, cil_tree::CILTree, Const, Int, Type};
use rustc_ast::InlineAsmTemplatePiece;
use rustc_codegen_clr_place::place_address;
use rustc_codegen_clr_type::GetTypeExt;
use rustc_middle::mir::{BasicBlock, InlineAsmOperand};

/// The instructions that only ask the processor about itself.
const QUERIES: [&str; 2] = ["cpuid", "xgetbv"];
pub fn inline_asm<'tcx>(
    template: &[InlineAsmTemplatePiece],
    operands: &[InlineAsmOperand<'tcx>],
    targets: &[BasicBlock],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Vec<CILTree> {
    let text: String = template
        .iter()
        .map(|piece| match piece {
            InlineAsmTemplatePiece::String(text) => text.as_ref(),
            InlineAsmTemplatePiece::Placeholder { .. } => " ",
        })
        .collect();
    let is_query = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| QUERIES.contains(&word));
    if !is_query {
        eprintln!("Inline assembly is not yet supported!");
        return vec![V1Root::throw("Inline assembly is not yet supported!", ctx).into()];
    }
    let mut trees: Vec<CILTree> = Vec::new();
    for operand in operands {
        let (InlineAsmOperand::Out {
            place: Some(place), ..
        }
        | InlineAsmOperand::InOut {
            out_place: Some(place),
            ..
        }) = operand
        else {
            continue;
        };
        let ty = ctx.monomorphize(place.ty(ctx.body(), ctx.tcx()).ty);
        let size = ctx.layout_of(ty).size.bytes();
        let address = place_address(place, ctx).cast_ptr(ctx.nptr(Type::Int(Int::U8)));
        trees.push(
            V1Root::InitBlk {
                dst: Box::new(address),
                val: Box::new(V1Node::V2(ctx.alloc_node(Const::U8(0)))),
                count: Box::new(V1Node::V2(ctx.alloc_node(Const::USize(size)))),
            }
            .into(),
        );
    }
    if let Some(target) = targets.first() {
        trees.push(
            V1Root::GoTo {
                target: target.as_u32(),
                sub_target: 0,
            }
            .into(),
        );
    }
    trees
}
