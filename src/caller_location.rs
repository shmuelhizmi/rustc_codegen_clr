//! Where a call was made from, for `#[track_caller]`. A function with that attribute takes the place as one more
//! argument, after its own. A call made inside such a function hands on the place the function was given; any
//! other call names its own place in the source.
use crate::assembly::MethodCompileCtx;
use cilly::cil_node::V1Node;
use rustc_codegen_clr_call::CallInfo;
use rustc_codgen_clr_operand::constant::load_const_value;
use rustc_middle::mir::SourceInfo;

/// The place of the call at `source_info`, as the `&'static Location` a `#[track_caller]` callee is passed.
pub(crate) fn of_call<'tcx>(source_info: SourceInfo, ctx: &mut MethodCompileCtx<'tcx, '_>) -> V1Node {
    let tcx = ctx.tcx();
    let given = ctx
        .instance()
        .def
        .requires_caller_location(tcx)
        .then(|| given_argument(ctx));
    let body = ctx.body();
    body.caller_location_span(source_info, given, tcx, |span| {
        let location = tcx.span_as_caller_location(span);
        load_const_value(location, tcx.caller_location_ty(), ctx)
    })
}
/// The place the function being compiled was called from: its last argument.
fn given_argument(ctx: &mut MethodCompileCtx<'_, '_>) -> V1Node {
    let instance = ctx.instance();
    let inputs = CallInfo::sig_from_instance_(instance, ctx).sig().inputs().len();
    V1Node::V2(ctx.alloc_node(cilly::v2::CILNode::LdArg(
        u32::try_from(inputs - 1).unwrap(),
    )))
}
