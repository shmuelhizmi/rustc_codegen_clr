//! Unwinding in C. A panic does not jump out of the functions it passes through. `_Unwind_RaiseException` leaves
//! the exception in a slot of the thread and returns, and each call a panic can come back from is followed by a
//! look at the slot. A function with cleanup takes the exception out of the slot into a local of its own, runs
//! its cleanup blocks, which are blocks like any other here, and puts the exception back when cleanup resumes
//! the unwinding. Then it returns, as does a function with no cleanup, and its caller looks at the slot in turn.
//! `catch_unwind` is where the exception is taken out for good. No stack is cut, so no register is lost and no
//! local needs to be volatile, and gcc and tcc run the same code.
use crate::assembly::MethodCompileCtx;
use cilly::{
    basic_block::BasicBlock, call, cil_node::V1Node, cil_root::V1Root, cil_tree::CILTree,
    cilnode::MethodKind, IntoAsmIndex, MethodRef, Type,
};
use rustc_codegen_clr_type::GetTypeExt;
use rustc_middle::mir::{Body, Terminator, TerminatorKind, UnwindAction};

/// What one function needs to let a panic through.
pub(crate) struct Unwinding {
    /// The local the exception is kept in while cleanup runs, in a function that has cleanup.
    exception: Option<u32>,
    /// The block that returns to the caller with the exception in the slot, and whether any block jumps to it.
    exit: (u32, bool),
    /// The block that ends the program: a panic came back to where none may pass.
    terminate: (u32, bool),
}
impl Unwinding {
    /// Nothing when panics abort, or when the output is not C: .NET has exceptions of its own.
    pub(crate) fn new<'tcx>(
        mir: &Body<'tcx>,
        locals: &mut Vec<cilly::v2::method::LocalDef>,
        ctx: &mut MethodCompileCtx<'tcx, '_>,
    ) -> Option<Self> {
        if !*crate::config::C_MODE
            || *crate::config::NO_UNWIND
            || !ctx.tcx().sess.panic_strategy().unwinds()
        {
            return None;
        }
        let exception = mir.basic_blocks.iter().any(|block| block.is_cleanup).then(|| {
            let void_ptr = ctx.nptr(Type::Void);
            locals.push((Some("unwinding".into_idx(ctx)), ctx.alloc_type(void_ptr)));
            u32::try_from(locals.len() - 1).unwrap()
        });
        let blocks = u32::try_from(mir.basic_blocks.len()).unwrap();
        Some(Self {
            exception,
            exit: (blocks, false),
            terminate: (blocks + 1, false),
        })
    }
    /// Adds to the lowered terminator what it does when a panic passes.
    pub(crate) fn lower<'tcx>(
        &mut self,
        terminator: &Terminator<'tcx>,
        trees: &mut Vec<CILTree>,
        ctx: &mut MethodCompileCtx<'tcx, '_>,
    ) {
        match &terminator.kind {
            TerminatorKind::UnwindResume => {
                let exception = self.exception.expect("cleanup in a function with none");
                let resume = header_function("rcl_unwind_resume", [ctx.nptr(Type::Void)], Type::Void, ctx);
                self.exit.1 = true;
                *trees = vec![
                    V1Root::Call {
                        site: resume,
                        args: [V1Node::LDLoc(exception)].into(),
                    }
                    .into(),
                    jump(self.exit.0).into(),
                ];
            }
            TerminatorKind::Call { unwind, .. }
            | TerminatorKind::Drop { unwind, .. }
            | TerminatorKind::Assert { unwind, .. } => {
                // The last tree is the jump to where the call returns to, or what ends the program when a call
                // that does not return did: the look comes before it. A drop of nothing is that jump alone.
                if trees.len() < 2 {
                    return;
                }
                if let Some(look) = self.look(*unwind, ctx) {
                    trees.insert(trees.len() - 1, look.into());
                }
            }
            _ => (),
        }
    }
    /// The look at the slot after a call, and the jump it takes when a panic came back.
    fn look(&mut self, action: UnwindAction, ctx: &mut MethodCompileCtx<'_, '_>) -> Option<V1Root> {
        let (cond, target) = match action {
            // A panic cannot come back: the callee does not unwind.
            UnwindAction::Unreachable => return None,
            UnwindAction::Continue => {
                self.exit.1 = true;
                let unwinding = header_function("rcl_unwinding", [], Type::Bool, ctx);
                (call!(unwinding, []), self.exit.0)
            }
            UnwindAction::Terminate(_) => {
                self.terminate.1 = true;
                let unwinding = header_function("rcl_unwinding", [], Type::Bool, ctx);
                (call!(unwinding, []), self.terminate.0)
            }
            UnwindAction::Cleanup(cleanup) => {
                let exception = self.exception.expect("cleanup in a function with none");
                let void_ptr = ctx.nptr(Type::Void);
                let caught = header_function("rcl_unwind_caught", [ctx.nptr(void_ptr)], Type::Bool, ctx);
                let slot = V1Node::V2(ctx.alloc_node(cilly::v2::CILNode::LdLocA(exception)))
                    .cast_ptr(ctx.nptr(void_ptr));
                (call!(caught, [slot]), cleanup.as_u32())
            }
        };
        Some(V1Root::BTrue {
            target,
            sub_target: 0,
            cond,
        })
    }
    /// The blocks a panic leaves the function through, where any block jumps to them.
    pub(crate) fn blocks<'tcx>(
        self,
        mir: &Body<'tcx>,
        ctx: &mut MethodCompileCtx<'tcx, '_>,
    ) -> Vec<BasicBlock> {
        let mut blocks = Vec::new();
        if self.exit.1 {
            // What is returned is whatever the return place holds: the caller does not read it.
            let ret = ctx.monomorphize(mir.return_ty());
            let root = if ctx.type_from_cache(ret) == Type::Void {
                V1Root::VoidRet
            } else {
                V1Root::Ret {
                    tree: V1Node::LDLoc(0),
                }
            };
            blocks.push(BasicBlock::new(vec![root.into()], self.exit.0, None));
        }
        if self.terminate.1 {
            let terminate = header_function("rcl_unwind_terminate", [], Type::Void, ctx);
            let trees = vec![
                V1Root::Call {
                    site: terminate,
                    args: [].into(),
                }
                .into(),
                V1Root::throw("A panic passed where none may.", ctx).into(),
            ];
            blocks.push(BasicBlock::new(trees, self.terminate.0, None));
        }
        blocks
    }
}
fn jump(target: u32) -> V1Root {
    V1Root::GoTo {
        target,
        sub_target: 0,
    }
}
/// A function of the C header.
fn header_function<const N: usize>(
    name: &str,
    inputs: [Type; N],
    output: Type,
    ctx: &mut MethodCompileCtx<'_, '_>,
) -> cilly::Interned<MethodRef> {
    let function = MethodRef::new(
        *ctx.main_module(),
        ctx.alloc_string(name),
        ctx.sig(inputs, output),
        MethodKind::Static,
        vec![].into(),
    );
    ctx.alloc_methodref(function)
}
