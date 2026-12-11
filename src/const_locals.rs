//! Locals that only ever hold one constant are read where the constant lies.
//!
//! `TABLE[i]`, with `const TABLE: [u32; 2048]`, is in MIR a local that is given the whole constant and then
//! indexed. Written out as C, that copies the table to the stack on every pass of the loop around it: no C
//! compiler sees through a copy of that size, as LLVM does. So a local that is stored to once, with a
//! constant whose bytes hold no pointer, and is otherwise only read (copied, moved, borrowed shared, indexed) is
//! not stored at all: every read of it, and every address taken of it, is of the constant's own bytes.
use cilly::{
    v2::{BasicBlock, CILNode, CILRoot, MethodDef},
    Assembly, Const, Interned,
};
use rustc_middle::mir::{
    visit::{MutatingUseContext, NonMutatingUseContext, PlaceContext, Visitor},
    Body, Local, Location, Operand, Rvalue, StatementKind,
};

/// How each local of a body is used: the number of stores to the whole of it, and whether it is changed in any
/// other way or has an address taken that something could write through.
struct Uses {
    stores: Vec<u32>,
    changed: Vec<bool>,
}
impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_local(&mut self, local: Local, context: PlaceContext, _: Location) {
        use NonMutatingUseContext::{Copy, FakeBorrow, Inspect, Move, PlaceMention, Projection, SharedBorrow};
        match context {
            PlaceContext::NonUse(_)
            | PlaceContext::NonMutatingUse(
                Copy | FakeBorrow | Inspect | Move | PlaceMention | Projection | SharedBorrow,
            ) => {}
            PlaceContext::MutatingUse(MutatingUseContext::Store) => self.stores[local.as_usize()] += 1,
            _ => self.changed[local.as_usize()] = true,
        }
    }
}

/// The locals of the body `ctx` compiles, as the C function numbers them, whose one store is of a constant and
/// which nothing else changes. A value another can change behind a shared borrow is copied as before.
fn held_constants<'tcx>(mir: &Body<'tcx>, ctx: &mut crate::assembly::MethodCompileCtx<'tcx, '_>) -> Vec<u32> {
    let locals = mir.local_decls.len();
    let mut uses = Uses { stores: vec![0; locals], changed: vec![false; locals] };
    uses.visit_body(mir);
    let mut given = vec![0_u32; locals];
    for block in mir.basic_blocks.iter() {
        for statement in &block.statements {
            let StatementKind::Assign(assign) = &statement.kind else {
                continue;
            };
            if let (place, Rvalue::Use(Operand::Constant(_), ..)) = &**assign {
                if place.projection.is_empty() {
                    given[place.local.as_usize()] += 1;
                }
            }
        }
    }
    let typing_env = rustc_middle::ty::TypingEnv::fully_monomorphized();
    (mir.arg_count + 1..locals)
        .filter(|local| uses.stores[*local] == 1 && given[*local] == 1 && !uses.changed[*local])
        .filter(|local| mir.spread_arg.map_or(true, |spread| spread.as_usize() != *local))
        .filter(|local| {
            let ty = ctx.monomorphize(mir.local_decls[Local::from_usize(*local)].ty);
            ty.is_freeze(ctx.tcx(), typing_env)
        })
        .filter_map(|local| u32::try_from(local - mir.arg_count).ok())
        .collect()
}

/// Whether an address is of a constant's bytes that hold no pointer: nothing ever writes there.
fn in_constant_bytes(asm: &Assembly, addr: Interned<CILNode>) -> bool {
    match &asm[addr] {
        CILNode::Const(constant) => matches!(**constant, Const::ByteBuffer { .. }),
        CILNode::PtrCast(inner, _) | CILNode::RefToPtr(inner) => in_constant_bytes(asm, *inner),
        _ => false,
    }
}

/// The value the one store to `local` gives it, if it is a read of a constant's bytes.
fn constant_given(asm: &Assembly, blocks: &[BasicBlock], local: u32) -> Option<(Interned<CILNode>, Interned<CILNode>)> {
    let mut stored = blocks.iter().flat_map(BasicBlock::iter_roots).filter_map(|root| match &asm[root] {
        CILRoot::StLoc(to, value) if *to == local => Some(*value),
        _ => None,
    });
    let value = stored.next()?;
    if stored.any(|other| other != value) {
        return None;
    }
    match &asm[value] {
        CILNode::LdInd { addr, volatile: false, .. } if in_constant_bytes(asm, *addr) => Some((value, *addr)),
        _ => None,
    }
}

/// Has the locals of `method` that hold one constant read in place (see the module).
pub(crate) fn read_in_place<'tcx>(
    mir: &Body<'tcx>,
    method: &mut MethodDef,
    ctx: &mut crate::assembly::MethodCompileCtx<'tcx, '_>,
) {
    let held = held_constants(mir, ctx);
    if held.is_empty() {
        return;
    }
    let Some(blocks) = method.implementation_mut().blocks_mut() else {
        return;
    };
    for local in held {
        let Some((value, addr)) = constant_given(ctx, blocks, local) else {
            continue;
        };
        let before = blocks.clone();
        let (value, addr) = (ctx[value].clone(), ctx[addr].clone());
        let bare = std::cell::Cell::new(false);
        for block in blocks.iter_mut() {
            block.map_roots(
                ctx,
                &mut |root, _| match root {
                    CILRoot::StLoc(to, _) if to == local => CILRoot::Nop,
                    other => other,
                },
                &mut |node, asm| match node {
                    CILNode::LdLoc(read) if read == local => value.clone(),
                    CILNode::RefToPtr(inner) if asm[inner] == CILNode::LdLocA(local) => addr.clone(),
                    other => other,
                },
            );
        }
        // An address of the local that is no pointer yet has no constant to stand for it: the local stays.
        for block in blocks.iter_mut() {
            block.map_roots(ctx, &mut |root, _| root, &mut |node, _| {
                if node == CILNode::LdLocA(local) {
                    bare.set(true);
                }
                node
            });
        }
        if bare.get() {
            *blocks = before;
        }
    }
}
