//! A value moved whole into a field is written where it goes.
//!
//! `Wrapper { inner: value }` is in MIR a local that is given the value and then moved into the field of another,
//! and Rust wraps at every turn: an iterator in its adapter, a value in `Some`, an array in the iterator over
//! it. Written out as C, each wrapping is a copy of the whole value. tcc makes every one, and an optimising
//! compiler at its first level keeps most. So a local whose every use lies in one block, before one move of the
//! whole of it into a field of another local (or into that local), with nothing between that could tell the
//! difference, is no local: what wrote it writes the field.
//!
//! Nothing between can tell the difference when the statements from the first that names the local to the move
//! read and write only locals by their own names: no call, no read or write through a pointer, and the local's
//! address given to nothing. A part of the local the block does not write before the move was never written at
//! all, every use being in the block, so what the field holds there in its place is of no account.
use cilly::{
    v2::{BasicBlock, CILIter, CILIterElem, CILNode, CILRoot, FieldDesc, MethodDef, MethodImpl},
    Assembly, Interned,
};

/// The most statements looked through between a local's first use and its move.
const REACH: usize = 64;

/// The local an address is of, or of a field of: `&local`, `&local.field`, `&local.field.field`.
fn place_of(asm: &Assembly, addr: Interned<CILNode>) -> Option<u32> {
    match &asm[addr] {
        CILNode::LdLocA(local) => Some(*local),
        CILNode::LdFieldAddress { addr, .. } => place_of(asm, *addr),
        _ => None,
    }
}

/// How often a statement names `local`, and whether each address of it there is only a place read or written.
fn names(asm: &Assembly, root: &CILRoot, local: u32) -> (usize, bool) {
    let (mut named, mut addresses, mut places) = (0, 0, 0);
    match root {
        CILRoot::SetField(set) => places += usize::from(place_of(asm, set.1) == Some(local)),
        CILRoot::StLoc(to, _) => named += usize::from(*to == local),
        _ => {}
    }
    for elem in CILIter::new(root.clone(), asm) {
        match elem {
            CILIterElem::Node(CILNode::LdLoc(read)) if read == local => named += 1,
            CILIterElem::Node(CILNode::LdLocA(of)) if of == local => {
                named += 1;
                addresses += 1;
            }
            CILIterElem::Node(CILNode::LdField { addr, .. } | CILNode::LdInd { addr, .. }) => {
                places += usize::from(place_of(asm, addr) == Some(local));
            }
            _ => {}
        }
    }
    (named, addresses == places)
}

/// Whether a value is worked out from locals, arguments and constants alone: it calls nothing and reads through
/// no pointer.
fn plain_value(asm: &Assembly, value: Interned<CILNode>) -> bool {
    CILIter::new(asm[value].clone(), asm).all(|elem| match elem {
        CILIterElem::Node(node) => match node {
            CILNode::Const(_)
            | CILNode::LdLoc(_)
            | CILNode::LdLocA(_)
            | CILNode::LdArg(_)
            | CILNode::SizeOf(_)
            | CILNode::BinOp(..)
            | CILNode::UnOp(..)
            | CILNode::IntCast { .. }
            | CILNode::FloatCast { .. }
            | CILNode::PtrCast(..)
            | CILNode::RefToPtr(_)
            | CILNode::LdFieldAddress { .. } => true,
            CILNode::LdField { addr, .. } | CILNode::LdInd { addr, .. } => place_of(asm, addr).is_some(),
            CILNode::Call(call) => {
                let name: &str = &asm[asm[call.0].name()];
                name == "transmute"
            }
            _ => false,
        },
        CILIterElem::Root(_) => true,
    })
}

/// Whether a statement only gives a local, or a field of one, a plain value.
fn plain(asm: &Assembly, root: &CILRoot) -> bool {
    match root {
        CILRoot::Nop | CILRoot::SourceFileInfo { .. } => true,
        CILRoot::StLoc(_, value) => plain_value(asm, *value),
        CILRoot::SetField(set) => place_of(asm, set.1).is_some() && plain_value(asm, set.2),
        _ => false,
    }
}

/// Where a moved local goes: the whole of another local, or a field at an address in one.
#[derive(Clone)]
enum Target {
    Local(u32),
    Field(Interned<FieldDesc>, Interned<CILNode>),
}

/// Whether a statement between a local's first use and its move may name `holder`, the local it is moved into:
/// only to give another field of it a value, where no two fields share bytes.
fn beside(asm: &Assembly, root: &CILRoot, holder: u32, target: &Target) -> bool {
    let Target::Field(moved_to, at) = target else {
        return false;
    };
    let CILRoot::SetField(set) = root else {
        return false;
    };
    let (field, addr, value) = (set.0, set.1, set.2);
    let apart = asm
        .class_ref_to_def(asm[field].owner())
        .is_some_and(|def| asm.get_class_def(def).has_nonveralpping_layout());
    asm[*at] == CILNode::LdLocA(holder)
        && asm[addr] == CILNode::LdLocA(holder)
        && field != *moved_to
        && apart
        && !CILIter::new(asm[value].clone(), asm).any(|elem| {
            matches!(elem, CILIterElem::Node(CILNode::LdLoc(l) | CILNode::LdLocA(l)) if l == holder)
        })
}

/// Every local a statement names, each once.
fn locals_named(asm: &Assembly, root: &CILRoot) -> Vec<u32> {
    let mut named: Vec<u32> = CILIter::new(root.clone(), asm)
        .filter_map(|elem| match elem {
            CILIterElem::Node(CILNode::LdLoc(local) | CILNode::LdLocA(local)) => Some(local),
            _ => None,
        })
        .collect();
    if let CILRoot::StLoc(local, _) = root {
        named.push(*local);
    }
    named.sort_unstable();
    named.dedup();
    named
}

/// Has the locals of `method` that are only moved into a field written there (see the module).
pub(crate) fn written_in_place(method: &mut MethodDef, asm: &mut Assembly) {
    let MethodImpl::MethodBody { blocks, locals } = method.implementation_mut() else {
        return;
    };
    // The statements that name each local, as (block, statement), and the locals a handler names.
    let mut uses: Vec<Vec<(usize, usize)>> = vec![vec![]; locals.len()];
    let mut elsewhere = vec![false; locals.len()];
    for (at, block) in blocks.iter().enumerate() {
        for (index, root) in block.roots().iter().enumerate() {
            for local in locals_named(asm, &asm[*root]) {
                uses[local as usize].push((at, index));
            }
        }
        for root in block.handler().into_iter().flatten().flat_map(BasicBlock::iter_roots) {
            for local in locals_named(asm, &asm[root]) {
                elsewhere[local as usize] = true;
            }
        }
    }
    let mut moved = 0_u64;
    for at in 0..blocks.len() {
        for moved_at in 0..blocks[at].roots().len() {
            let roots = blocks[at].roots();
            // The move: the whole of a local given to another, or to a field of one.
            let (local, target, holder) = match &asm[roots[moved_at]] {
                CILRoot::StLoc(to, value) => match &asm[*value] {
                    CILNode::LdLoc(local) if *local != *to => (*local, Target::Local(*to), *to),
                    _ => continue,
                },
                CILRoot::SetField(set) => match (&asm[set.2], place_of(asm, set.1)) {
                    (CILNode::LdLoc(local), Some(holder)) if *local != holder => {
                        (*local, Target::Field(set.0, set.1), holder)
                    }
                    _ => continue,
                },
                _ => continue,
            };
            let same_type = match &target {
                Target::Local(to) => locals[*to as usize].1 == locals[local as usize].1,
                Target::Field(field, _) => asm[*field].tpe() == asm[locals[local as usize].1],
            };
            let named = &uses[local as usize];
            let Some(first) = named.iter().map(|(_, index)| *index).min() else {
                continue;
            };
            if !same_type
                || elsewhere[local as usize]
                || named.iter().any(|(block, index)| *block != at || *index > moved_at)
                || first == moved_at
                || moved_at - first > REACH
            {
                continue;
            }
            // The move names the local once; the first statement gives the whole of it a value of any kind, or
            // is plain as the rest are.
            let whole = match &asm[roots[first]] {
                CILRoot::StLoc(to, _) if *to == local => names(asm, &asm[roots[first]], local).0 == 1,
                _ => false,
            };
            let quiet = (first..moved_at).all(|index| {
                let root = &asm[roots[index]];
                let (holder_named, _) = names(asm, root, holder);
                (holder_named == 0 || beside(asm, root, holder, &target))
                    && names(asm, root, local).1
                    && ((index == first && whole) || plain(asm, root))
            });
            if !quiet || names(asm, &asm[roots[moved_at]], local).0 != 1 {
                continue;
            }
            let rewritten: Vec<usize> = named.iter().map(|(_, index)| *index).filter(|index| *index != moved_at).collect();
            for index in &rewritten {
                let root = asm[blocks[at].roots()[*index]].clone();
                let root = root.map(
                    asm,
                    &mut |root, _| match (root, &target) {
                        (CILRoot::StLoc(to, value), Target::Local(holder)) if to == local => CILRoot::StLoc(*holder, value),
                        (CILRoot::StLoc(to, value), Target::Field(field, addr)) if to == local => {
                            CILRoot::SetField(Box::new((*field, *addr, value)))
                        }
                        (other, _) => other,
                    },
                    &mut |node, _| match (node, &target) {
                        (CILNode::LdLoc(read), Target::Local(holder)) if read == local => CILNode::LdLoc(*holder),
                        (CILNode::LdLocA(of), Target::Local(holder)) if of == local => CILNode::LdLocA(*holder),
                        (CILNode::LdLoc(read), Target::Field(field, addr)) if read == local => {
                            CILNode::LdField { addr: *addr, field: *field }
                        }
                        (CILNode::LdLocA(of), Target::Field(field, addr)) if of == local => {
                            CILNode::LdFieldAddress { addr: *addr, field: *field }
                        }
                        (other, _) => other,
                    },
                );
                blocks[at].roots_mut()[*index] = asm.alloc_root(root);
            }
            blocks[at].roots_mut()[moved_at] = asm.alloc_root(CILRoot::Nop);
            moved += 1;
            // The statements that named the local name the one that holds it now.
            uses[local as usize].clear();
            for index in rewritten {
                if !uses[holder as usize].contains(&(at, index)) {
                    uses[holder as usize].push((at, index));
                }
            }
        }
    }
    if moved != 0 {
        cilly::utilis::record_count("moved_locals", moved);
    }
}
