//! C mode: a vector is a struct that holds its elements, and every vector operation calls a function of the C
//! header that works one element at a time. The functions here are the callers: `simd_xor(a, b)` takes the
//! address of its result and of each operand and passes them on, with the element counts, to `rcl_simd_xor_u32`.
use crate::{
    asm::MissingMethodPatcher, cilnode::MethodKind, tpe::simd::SIMDElem, Assembly, BasicBlock,
    CILNode, CILRoot, Const, Float, Int, Interned, MethodImpl, MethodRef, Type,
};

/// Which type an operation's header function is named after.
#[derive(Clone, Copy)]
enum Named {
    /// The element of the operand at this index.
    Operand(usize),
    /// The element of the result.
    Result,
    /// The element of the first operand, then that of the result.
    Both,
    /// No type: the function is for one type alone.
    Nothing,
}
/// Each intrinsic, the stem of its header function, and the type that completes the function's name.
const OPERATIONS: &[(&str, &str, Named)] = &[
    ("simd_add", "add", Named::Operand(0)),
    ("simd_sub", "sub", Named::Operand(0)),
    ("simd_mul", "mul", Named::Operand(0)),
    ("simd_div", "div", Named::Operand(0)),
    ("simd_rem", "rem", Named::Operand(0)),
    ("simd_and", "and", Named::Operand(0)),
    ("simd_or", "or", Named::Operand(0)),
    ("simd_xor", "xor", Named::Operand(0)),
    ("simd_shl", "shl", Named::Operand(0)),
    ("simd_shr", "shr", Named::Operand(0)),
    ("simd_saturating_add", "saturating_add", Named::Operand(0)),
    ("simd_saturating_sub", "saturating_sub", Named::Operand(0)),
    ("simd_minimum_number_nsz", "minimum_number", Named::Operand(0)),
    ("simd_maximum_number_nsz", "maximum_number", Named::Operand(0)),
    ("simd_eq", "eq", Named::Operand(0)),
    ("simd_ne", "ne", Named::Operand(0)),
    ("simd_lt", "lt", Named::Operand(0)),
    ("simd_le", "le", Named::Operand(0)),
    ("simd_gt", "gt", Named::Operand(0)),
    ("simd_ge", "ge", Named::Operand(0)),
    ("simd_neg", "neg", Named::Operand(0)),
    ("simd_bswap", "bswap", Named::Operand(0)),
    ("simd_bitreverse", "bitreverse", Named::Operand(0)),
    ("simd_ctlz", "ctlz", Named::Operand(0)),
    ("simd_cttz", "cttz", Named::Operand(0)),
    ("simd_ctpop", "ctpop", Named::Operand(0)),
    ("simd_fabs", "fabs", Named::Operand(0)),
    ("simd_fsqrt", "fsqrt", Named::Operand(0)),
    ("simd_ceil", "ceil", Named::Operand(0)),
    ("simd_floor", "floor", Named::Operand(0)),
    ("simd_round", "round", Named::Operand(0)),
    ("simd_trunc", "trunc", Named::Operand(0)),
    ("simd_round_ties_even", "round_ties_even", Named::Operand(0)),
    ("simd_fsin", "fsin", Named::Operand(0)),
    ("simd_fcos", "fcos", Named::Operand(0)),
    ("simd_fexp", "fexp", Named::Operand(0)),
    ("simd_fexp2", "fexp2", Named::Operand(0)),
    ("simd_flog", "flog", Named::Operand(0)),
    ("simd_flog2", "flog2", Named::Operand(0)),
    ("simd_flog10", "flog10", Named::Operand(0)),
    ("simd_fma", "fma", Named::Operand(0)),
    ("simd_relaxed_fma", "fma", Named::Operand(0)),
    ("simd_cast", "cast", Named::Both),
    ("simd_as", "cast", Named::Both),
    ("simd_splat", "splat", Named::Result),
    ("simd_extract", "extract", Named::Operand(0)),
    ("simd_extract_dyn", "extract", Named::Operand(0)),
    ("simd_insert", "insert", Named::Operand(0)),
    ("simd_insert_dyn", "insert", Named::Operand(0)),
    ("simd_shuffle", "shuffle", Named::Operand(0)),
    ("simd_select_bitmask", "select_bitmask", Named::Result),
    ("simd_bitmask", "bitmask", Named::Operand(0)),
    ("simd_reduce_add_ordered", "reduce_add_ordered", Named::Operand(0)),
    ("simd_reduce_mul_ordered", "reduce_mul_ordered", Named::Operand(0)),
    ("simd_reduce_add_unordered", "reduce_add", Named::Operand(0)),
    ("simd_reduce_mul_unordered", "reduce_mul", Named::Operand(0)),
    ("simd_reduce_and", "reduce_and", Named::Operand(0)),
    ("simd_reduce_or", "reduce_or", Named::Operand(0)),
    ("simd_reduce_xor", "reduce_xor", Named::Operand(0)),
    ("simd_reduce_min", "reduce_min", Named::Operand(0)),
    ("simd_reduce_max", "reduce_max", Named::Operand(0)),
    ("simd_reduce_any", "reduce_any", Named::Operand(0)),
    ("simd_reduce_all", "reduce_all", Named::Operand(0)),
];
/// The x86 instructions LLVM has intrinsics of its own for, by LLVM's names without `llvm.x86.` and with `_` for
/// each `.`. The header function of each is `rcl_simd_x86_` and this name. They are the ones of SSE and SSE2,
/// which every x86-64 processor has, and the later ones the header's `cpuid` says the processor has.
const X86: &[&str] = &[
    "sse_cmp_ps",
    "sse_cmp_ss",
    "sse_max_ps",
    "sse_max_ss",
    "sse_min_ps",
    "sse_min_ss",
    "sse_rcp_ps",
    "sse_rcp_ss",
    "sse_rsqrt_ps",
    "sse_rsqrt_ss",
    "sse_cvtss2si",
    "sse_cvttss2si",
    "sse_cvtss2si64",
    "sse_cvttss2si64",
    "sse2_cmp_pd",
    "sse2_cmp_sd",
    "sse2_max_pd",
    "sse2_max_sd",
    "sse2_min_pd",
    "sse2_min_sd",
    "sse2_cvtsd2si",
    "sse2_cvttsd2si",
    "sse2_cvtsd2si64",
    "sse2_cvttsd2si64",
    "sse2_cvtps2dq",
    "sse2_cvttps2dq",
    "sse2_cvtpd2dq",
    "sse2_cvttpd2dq",
    "sse2_cvtsd2ss",
    "sse2_packsswb_128",
    "sse2_packssdw_128",
    "sse2_packuswb_128",
    "sse2_pmadd_wd",
    "sse2_psad_bw",
    "sse2_psll_w",
    "sse2_psll_d",
    "sse2_psll_q",
    "sse2_psrl_w",
    "sse2_psrl_d",
    "sse2_psrl_q",
    "sse2_psra_w",
    "sse2_psra_d",
    "sse3_ldu_dq",
    "ssse3_pshuf_b_128",
    "ssse3_pmadd_ub_sw_128",
    "sse42_crc32_32_8",
    "sse42_crc32_32_16",
    "sse42_crc32_32_32",
    "sse42_crc32_64_64",
    "avx_ldu_dq_256",
    "avx2_pshuf_b",
    "avx2_permd",
    "avx2_permps",
    "avx2_pmadd_wd",
    "avx2_pmadd_ub_sw",
    "avx2_psad_bw",
    "avx2_psllv_d",
    "avx2_psllv_d_256",
    "avx2_psllv_q",
    "avx2_psllv_q_256",
    "avx2_psrlv_d",
    "avx2_psrlv_d_256",
    "avx2_psrlv_q",
    "avx2_psrlv_q_256",
    "avx2_psrav_d",
    "avx2_psrav_d_256",
    "avx2_gather_d_d",
    "avx2_gather_d_d_256",
    "avx2_gather_d_q",
    "avx2_gather_d_q_256",
    "avx2_gather_q_d_256",
    "avx2_gather_q_q",
    "avx2_gather_q_q_256",
    "avx2_gather_d_ps",
    "avx2_gather_d_ps_256",
    "avx2_gather_d_pd",
    "avx2_gather_d_pd_256",
    "avx2_gather_q_ps_256",
    "avx2_gather_q_pd",
    "avx2_gather_q_pd_256",
    "bmi_pext_32",
    "bmi_pext_64",
    "bmi_pdep_32",
    "bmi_pdep_64",
    "pclmulqdq",
    "aesni_aesenc",
    "aesni_aesenclast",
    "aesni_aesdec",
    "aesni_aesdeclast",
    "aesni_aesimc",
    "aesni_aeskeygenassist",
    "sha1rnds4",
    "sha1nexte",
    "sha1msg1",
    "sha1msg2",
    "sha256rnds2",
    "sha256msg1",
    "sha256msg2",
    "xgetbv",
    "rdtsc",
    "rdtscp",
];
/// The comparisons of the first elements of two vectors that give an integer: `sse_comieq_ss` and the like.
fn x86_scalar_comparisons() -> impl Iterator<Item = String> {
    [("sse", "ss"), ("sse2", "sd")]
        .into_iter()
        .flat_map(|(set, scalar)| {
            ["comi", "ucomi"].into_iter().flat_map(move |order| {
                ["eq", "lt", "le", "gt", "ge", "neq"]
                    .into_iter()
                    .map(move |predicate| format!("{set}_{order}{predicate}_{scalar}"))
            })
        })
}
/// Whether the C mode has a function for this vector intrinsic.
#[must_use]
pub fn is_supported(intrinsic: &str) -> bool {
    intrinsic == SELECT || OPERATIONS.iter().any(|(name, _, _)| *name == intrinsic)
}
const SELECT: &str = "simd_select";
/// The number of elements of a vector. A vector of one element is that element.
fn count(tpe: Type) -> u64 {
    tpe.as_simdvector().map_or(1, |vec| u64::from(vec.count()))
}
/// The name the header gives the element type of a vector.
fn element(tpe: Type) -> &'static str {
    let elem = match tpe {
        Type::SIMDVector(vec) => vec.elem(),
        Type::Int(int) => SIMDElem::Int(int),
        Type::Float(float) => SIMDElem::Float(float),
        _ => panic!("{tpe:?} is no vector of integers or floats"),
    };
    match elem {
        SIMDElem::Int(Int::USize) => Int::U64.name(),
        SIMDElem::Int(Int::ISize) => Int::I64.name(),
        SIMDElem::Int(int @ (Int::U128 | Int::I128)) => {
            panic!("vectors of {} are not supported", int.name())
        }
        SIMDElem::Int(int) => int.name(),
        SIMDElem::Float(Float::F32) => "f32",
        SIMDElem::Float(Float::F64) => "f64",
        SIMDElem::Float(float) => panic!("vectors of {float:?} are not supported"),
    }
}
/// A call to the header function `name`: it gets the address the result goes to, the address of each of the
/// `operands`, and the two element counts.
fn header_call(
    asm: &mut Assembly,
    name: &str,
    result: Interned<CILNode>,
    operands: &[Interned<CILNode>],
    counts: (u64, u64),
) -> Interned<CILRoot> {
    let void_ptr = asm.nptr(Type::Void);
    let word = Type::Int(Int::USize);
    let mut inputs = vec![void_ptr; operands.len() + 1];
    inputs.extend([word, word]);
    let sig = asm.sig(inputs, Type::Void);
    let name = asm.alloc_string(name);
    let main_module = asm.main_module();
    let function = asm.alloc_methodref(MethodRef::new(
        *main_module,
        name,
        sig,
        MethodKind::Static,
        [].into(),
    ));
    let mut args = vec![asm.cast_ptr(result, Type::Void)];
    for operand in operands {
        args.push(asm.cast_ptr(*operand, Type::Void));
    }
    args.push(asm.alloc_node(Const::USize(counts.0)));
    args.push(asm.alloc_node(Const::USize(counts.1)));
    asm.alloc_root(CILRoot::call(function, args))
}
/// The addresses of a function's own arguments.
fn operand_addresses(asm: &mut Assembly, count: usize) -> Vec<Interned<CILNode>> {
    (0..count)
        .map(|arg| asm.alloc_node(CILNode::LdArgA(arg as u32)))
        .collect()
}
/// The body all the callers share: local 0 holds the result, `calls` fill it, and it is returned.
fn body(asm: &mut Assembly, mut calls: Vec<Interned<CILRoot>>, locals: &[Type]) -> MethodImpl {
    let result = asm.alloc_node(CILNode::LdLoc(0));
    calls.push(asm.alloc_root(CILRoot::Ret(result)));
    MethodImpl::MethodBody {
        blocks: vec![BasicBlock::new(calls, 0, None)],
        locals: locals
            .iter()
            .map(|local| (None, asm.alloc_type(*local)))
            .collect(),
    }
}
/// Adds the callers of the header's vector functions.
pub fn elementwise(asm: &mut Assembly, patcher: &mut MissingMethodPatcher) {
    let generic = OPERATIONS
        .iter()
        .map(|(intrinsic, stem, named)| ((*intrinsic).to_owned(), (*stem).to_owned(), *named));
    let x86 = X86
        .iter()
        .map(|name| (*name).to_owned())
        .chain(x86_scalar_comparisons())
        .map(|name| (format!("rcl_llvm_x86_{name}"), format!("x86_{name}"), Named::Nothing));
    for (intrinsic, stem, named) in generic.chain(x86).collect::<Vec<_>>() {
        let name = asm.alloc_string(intrinsic);
        let generator = move |mref: Interned<MethodRef>, asm: &mut Assembly| {
            let sig = asm[asm[mref].sig()].clone();
            let (inputs, output) = (sig.inputs(), *sig.output());
            let function = match named {
                Named::Operand(index) => format!("rcl_simd_{stem}_{}", element(inputs[index])),
                Named::Result => format!("rcl_simd_{stem}_{}", element(output)),
                Named::Both => {
                    format!("rcl_simd_{stem}_{}_{}", element(inputs[0]), element(output))
                }
                Named::Nothing => format!("rcl_simd_{stem}"),
            };
            let result = asm.alloc_node(CILNode::LdLocA(0));
            let operands = operand_addresses(asm, inputs.len());
            // An instruction that takes nothing, the count of cycles, has no first operand to count.
            let counts = (inputs.first().map_or(1, |first| count(*first)), count(output));
            let call = header_call(asm, &function, result, &operands, counts);
            body(asm, vec![call], &[output])
        };
        patcher.insert(name, Box::new(generator));
    }
    // A mask may have elements of another width than the vectors it selects from, so it is first packed into
    // one bit per element, and the selection reads the bits.
    let name = asm.alloc_string(SELECT);
    let generator = move |mref: Interned<MethodRef>, asm: &mut Assembly| {
        let sig = asm[asm[mref].sig()].clone();
        let (inputs, output) = (sig.inputs(), *sig.output());
        let counts = (count(inputs[0]), count(output));
        let result = asm.alloc_node(CILNode::LdLocA(0));
        let bits = asm.alloc_node(CILNode::LdLocA(1));
        let operands = operand_addresses(asm, 3);
        let pack = format!("rcl_simd_bitmask_{}", element(inputs[0]));
        let pack = header_call(asm, &pack, bits, &operands[..1], counts);
        let select = format!("rcl_simd_select_bitmask_{}", element(output));
        let select = header_call(
            asm,
            &select,
            result,
            &[bits, operands[1], operands[2]],
            counts,
        );
        body(asm, vec![pack, select], &[output, Type::Int(Int::U64)])
    };
    patcher.insert(name, Box::new(generator));
}
