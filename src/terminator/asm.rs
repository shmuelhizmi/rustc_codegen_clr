//! Inline assembly. None of it is assembled: the few instructions programs really reach are answered in C.
//! The instructions that ask the processor what it can do are answered instead of run: every register they fill
//! reads zero, which says a processor with no optional feature. A crate that asks before it uses vector
//! instructions then takes its plain code. `lock not` on a word in memory, which crates run as a cheap full
//! memory barrier, is a function of the C header, and so is `syscall`, which goes through the C library's
//! function of that name. Assembly with no instruction at all, which crates write to keep a value from the
//! optimiser, only hands each value it takes to where it gives it back. Any other instruction ends the program
//! where it is reached.
use crate::assembly::MethodCompileCtx;
use cilly::{
    cil_node::V1Node, cil_root::V1Root, cil_tree::CILTree, cilnode::MethodKind, Const, Int, MethodRef, Type,
};
use rustc_ast::InlineAsmTemplatePiece;
use rustc_codegen_clr_place::{place_address, place_set};
use rustc_codegen_clr_type::GetTypeExt;
use rustc_codgen_clr_operand::handle_operand;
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
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut trees: Vec<CILTree> = Vec::new();
    if without_comments(&text).trim().is_empty() {
        if let Some(moves) = pass_through(operands, ctx) {
            trees.extend(moves.into_iter().map(CILTree::from));
            trees.push(continue_at(targets, ctx));
            return trees;
        }
    }
    if let Some(flip) = lock_not(&words, operands, ctx) {
        trees.push(flip.into());
        trees.push(continue_at(targets, ctx));
        return trees;
    }
    if let Some(call) = syscall(&words, operands, ctx) {
        trees.extend(call.into_iter().map(CILTree::from));
        trees.push(continue_at(targets, ctx));
        return trees;
    }
    let is_query = words.iter().any(|word| QUERIES.contains(word));
    if !is_query {
        eprintln!("Inline assembly is not yet supported!");
        return vec![V1Root::throw("Inline assembly is not yet supported!", ctx).into()];
    }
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
    trees.push(continue_at(targets, ctx));
    trees
}
/// The assembly's text without its comments: `/* */`, and `//`, `#` or `;` to the end of a line.
fn without_comments(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start + 2..].split_once("*/").map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    kept.lines()
        .map(|line| line.split(['#', ';']).next().unwrap_or(""))
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}
/// What assembly with no instruction does: a register that is both read and written keeps its value, so the
/// value goes to where the register is stored afterwards. None when an operand is of another kind.
fn pass_through<'tcx>(
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<Vec<V1Root>> {
    let mut moves = Vec::new();
    for operand in operands {
        match operand {
            InlineAsmOperand::In { .. } | InlineAsmOperand::Const { .. } => {}
            InlineAsmOperand::InOut {
                in_value,
                out_place,
                ..
            } => {
                let value = handle_operand(in_value, ctx);
                if let Some(place) = out_place {
                    moves.push(place_set(place, value, ctx));
                }
            }
            _ => return None,
        }
    }
    Some(moves)
}
/// The jump to where the code after the assembly is. Assembly that says it does not return has no such place:
/// the program ends if it returns all the same.
fn continue_at(targets: &[BasicBlock], ctx: &mut MethodCompileCtx<'_, '_>) -> CILTree {
    match targets.first() {
        Some(target) => V1Root::GoTo {
            target: target.as_u32(),
            sub_target: 0,
        }
        .into(),
        None => V1Root::throw("Inline assembly that does not return returned!", ctx).into(),
    }
}
/// `lock not dword ptr [{0}]` and `lock not qword ptr [{0}]`: the call of the header function that flips the word
/// the one register operand points at.
fn lock_not<'tcx>(
    words: &[&str],
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<V1Root> {
    let name = match words {
        ["lock", "not", "dword", "ptr"] => "rcl_asm_lock_not_u32",
        ["lock", "not", "qword", "ptr"] => "rcl_asm_lock_not_u64",
        _ => return None,
    };
    let [InlineAsmOperand::In { value, .. }] = operands else {
        return None;
    };
    let void_ptr = ctx.nptr(Type::Void);
    let at = handle_operand(value, ctx).cast_ptr(void_ptr);
    let main = *ctx.main_module();
    let flip = MethodRef::new(
        main,
        ctx.alloc_string(name),
        ctx.sig([void_ptr], Type::Void),
        MethodKind::Static,
        vec![].into(),
    );
    Some(V1Root::Call {
        site: ctx.alloc_methodref(flip),
        args: [at].into(),
    })
}
/// The registers a system call takes its number and its six arguments in, in the order of the header function.
const SYSCALL_INPUTS: [&str; 7] = ["ax", "di", "si", "dx", "r10", "r8", "r9"];
/// The name of the register an operand is bound to, when it is bound to one.
fn register(reg: rustc_target::asm::InlineAsmRegOrRegClass) -> Option<String> {
    match reg {
        rustc_target::asm::InlineAsmRegOrRegClass::Reg(reg) => Some(reg.name().into_owned()),
        rustc_target::asm::InlineAsmRegOrRegClass::RegClass(_) => None,
    }
}
/// `syscall`, alone or followed by `ud2` where it does not return: the call of the header function with the
/// number and the arguments the registers hold, and its answer stored where `rax` goes. A register the assembly
/// does not fill is passed as zero.
fn syscall<'tcx>(
    words: &[&str],
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<Vec<V1Root>> {
    if !matches!(words, ["syscall"] | ["syscall", "ud2"]) {
        return None;
    }
    let mut inputs: [Option<V1Node>; 7] = Default::default();
    let mut answer = None;
    for operand in operands {
        let (reg, value, place) = match operand {
            InlineAsmOperand::In { reg, value } => (*reg, Some(value), None),
            InlineAsmOperand::InOut {
                reg,
                in_value,
                out_place,
                ..
            } => (*reg, Some(in_value), *out_place),
            InlineAsmOperand::Out { reg, place, .. } => (*reg, None, *place),
            _ => return None,
        };
        let name = register(reg)?;
        if let Some(value) = value {
            let slot = SYSCALL_INPUTS.iter().position(|input| *input == name.as_str())?;
            inputs[slot] = Some(cilly::conv_usize!(handle_operand(value, ctx)));
        }
        if let Some(place) = place {
            // The kernel answers in `rax`, and writes over `rcx` and `r11`, which no code reads afterwards.
            if name != "ax" {
                return None;
            }
            answer = Some(place);
        }
    }
    let usize_tpe = Type::Int(Int::USize);
    let main = *ctx.main_module();
    let function = MethodRef::new(
        main,
        ctx.alloc_string("rcl_asm_syscall"),
        ctx.sig([usize_tpe; 7], usize_tpe),
        MethodKind::Static,
        vec![].into(),
    );
    let function = ctx.alloc_methodref(function);
    let args: Vec<V1Node> = inputs
        .into_iter()
        .map(|input| input.unwrap_or_else(|| V1Node::V2(ctx.alloc_node(Const::USize(0)))))
        .collect();
    let call = cilly::call!(function, args);
    let Some(place) = answer else {
        return Some(vec![V1Root::Pop { tree: call }]);
    };
    let ty = ctx.monomorphize(place.ty(ctx.body(), ctx.tcx()).ty);
    if ctx.layout_of(ty).size.bytes() != 8 {
        return None;
    }
    let address = place_address(&place, ctx).cast_ptr(ctx.nptr(Type::Int(Int::ISize)));
    Some(vec![V1Root::STIndISize(address, cilly::conv_isize!(call))])
}
