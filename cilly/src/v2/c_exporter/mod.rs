// This exporter is WIP.
#![allow(dead_code, unused_imports, unused_variables, clippy::let_unit_value)]
use fxhash::FxHashSet;
use std::{collections::HashSet, io::Write, num::NonZero, path::Path};

use crate::{
    asm::LINKER_RECOVER,
    cilnode::MethodKind,
    config, typecheck,
    utilis::{assert_unique, encode},
    BiMap, IString, MethodImpl,
};

config!(NO_SFI, bool, false);
config!(ANSI_C, bool, false);
config!(NO_OPT, bool, false);
// Keeps the C file of a unit that compiled, for a person to read: `KEEP_C=1`.
config!(KEEP_C, bool, false);
config!(NO_DEBUG, bool, false);

config!(UB_CHECKS, bool, true);
config!(SHORT_TYPENAMES, bool, false);
config!(PARTS, u32, 1);
config!(ASCII_IDENTS, bool, false);
mod utilis;
use super::{
    basic_block::BlockId,
    bimap::{Interned, IntoBiMapIndex},
    branch_cond_to_name,
    cilnode::{ExtendKind, PtrCastRes},
    cilroot::BranchCond,
    class::{ClassDefIdx, StaticFieldDef},
    method::LocalDef,
    typecheck::TypeCheckError,
    Assembly, BinOp, CILNode, CILRoot, ClassRef, Const, Exporter, FnSig, Int, MethodDef, MethodRef,
    Type,
};
pub(crate) use utilis::is_header_declared;
use utilis::*;

pub struct CExporter {
    is_lib: bool,
    libs: Vec<String>,
    dirs: Vec<String>,
    metadata: Vec<u8>,
    curr_fname: Interned<IString>,
    /// Whether the assembly is one crate compiled on its own: an object file of a program, not the program.
    unit: bool,
    /// Whether the C says which Rust line each statement is of. Only debug information reads it.
    source_lines: bool,
    /// How many functions and statics were given a section (`own_section`), and how many share each.
    sections: u32,
    section_shared_by: u32,
    /// The definitions of the statics that are data. They follow the declarations of the functions, which they
    /// can point to.
    data_defs: Vec<u8>,
    /// The functions written in C that this unit's compiler cannot compile (`beside`): a file of their own, which
    /// the optimising compiler compiles to an object that is made one with the unit's.
    beside: Vec<u8>,
}
/// The C compiler of this crate, when it is not the one `CC` names.
static FAST_COMPILER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
impl CExporter {
    /// A crate that asks for no more than the first level of optimisation is compiled by the compiler `CC_FAST`
    /// names, when it names one: a fast C compiler for the crates a person is working on, and `CC`, an
    /// optimising one, for the rest. The first level is what a workspace gives its own crates to keep their
    /// tests quick; the build time an optimising C compiler takes for it is more than the tests get back.
    pub fn choose_c_compiler(optimised: bool) {
        if let (false, Ok(cc)) = (optimised, std::env::var("CC_FAST")) {
            let _ = FAST_COMPILER.set(cc);
        }
    }
    pub fn c_compiler() -> String {
        (FAST_COMPILER.get().cloned()).unwrap_or_else(|| std::env::var("CC").unwrap_or("cc".to_owned()))
    }
    pub fn is_tcc() -> bool {
        Self::c_compiler().contains("tcc")
    }
    /// The optimising compiler, when this crate's own is a fast one that is not it. Assembly is written for it:
    /// tcc has no assembler for Intel syntax or for vector instructions.
    fn compiler_of_assembly() -> Option<String> {
        let optimising = std::env::var("CC").unwrap_or("cc".to_owned());
        (Self::is_tcc() && !optimising.contains("tcc")).then_some(optimising)
    }
    /// Whether the C compiler compiles `_Thread_local` itself, found by compiling one line with it, once.
    /// tcc does since 2026; an older tcc falls back to the shared `.tbss` copy in `c_header.h`.
    pub fn native_tls() -> bool {
        static NATIVE_TLS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            let source = std::env::temp_dir().join(format!("rcl_tls_probe_{}.c", std::process::id()));
            let object = source.with_extension("o");
            let probe = "_Thread_local int probe;\nint read_probe(void) { return probe; }\n";
            let compiled = std::fs::write(&source, probe).is_ok()
                && std::process::Command::new(CExporter::c_compiler())
                    .arg("-c")
                    .arg(&source)
                    .arg("-o")
                    .arg(&object)
                    .output()
                    .is_ok_and(|out| out.status.success());
            let _ = std::fs::remove_file(&source);
            let _ = std::fs::remove_file(&object);
            compiled
        });
        *NATIVE_TLS
    }
    pub fn set_metadata(&mut self, metadata: impl Into<Vec<u8>>) {
        self.metadata = metadata.into();
    }
    /// Retrives correctly formatted .rustc section
    pub fn get_dot_rustc(&self) -> Vec<u8> {
        // Insert magic
        let mut section = b"rust".to_vec();
        // Insert version
        section.extend(9_u32.to_be_bytes());
        // Insert section length
        section.extend((self.metadata.len() as u64).to_le_bytes());
        // Insert metadata
        section.extend(&self.metadata);
        section
    }
    #[must_use]
    pub fn new(is_lib: bool, mut libs: Vec<String>, mut dirs: Vec<String>) -> Self {
        // TODO: fix LLVM not found bug.
        libs.retain(|l| !(l.contains("LLVM") || l.contains("gcc_s")));
        if Self::is_tcc() {
            dirs = vec![];
        }
        Self {
            is_lib,
            libs,
            dirs,
            metadata: vec![],
            curr_fname: Interned::from_index(NonZero::new(1).unwrap()),
            unit: false,
            source_lines: true,
            sections: 0,
            section_shared_by: 1,
            data_defs: vec![],
            beside: vec![],
        }
    }
    /// What goes before the definition of a function of an assembly compiled on its own, so that it has a section
    /// to itself and the linker can leave it out of a program that does not use it. An optimising compiler is
    /// asked for that on its command line; tcc has no such option, and is told function by function.
    fn own_section(&mut self) -> String {
        self.section(".text")
    }
    /// What goes before a definition so that it has a section to itself, whose name starts with `kind`.
    fn section(&mut self, kind: &str) -> String {
        if !(self.unit && Self::is_tcc()) {
            return String::new();
        }
        self.sections += 1;
        // The C library defines `__attribute__` away for a compiler it does not know; this spelling it leaves.
        format!("__attribute((section(\"{kind}.r{}\"))) ", self.sections / self.section_shared_by)
    }
    /// Declares the static `fname`, whose first value is `data`, as a C structure of its bytes and addresses,
    /// and writes its definition to `data_defs`.
    fn export_static_data(
        &mut self,
        asm: &Assembly,
        (storage, fname): (&str, &str),
        data: &super::class::StaticData,
        type_defs: &mut impl Write,
    ) -> std::io::Result<()> {
        use super::class::DataTarget;
        let mut pointers = data.pointers.clone();
        pointers.sort_by_key(|(offset, _, _)| *offset);
        // The members of the structure, each with the value it starts with when that is not zero.
        let mut members = Vec::new();
        let mut at = 0usize;
        let bytes_member = |members: &mut Vec<(String, Option<String>)>, from: usize, to: usize| {
            if from == to {
                return;
            }
            let run = &data.bytes[from..to];
            let used = run.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
            let value = (used != 0).then(|| byte_literal(&run[..used]));
            members.push((format!("uint8_t b{from}[{}]", to - from), value));
        };
        for (offset, target, into) in &pointers {
            let offset = *offset as usize;
            bytes_member(&mut members, at, offset);
            let address = match target {
                DataTarget::Static(field) => {
                    let field = asm[*field];
                    let class = &asm[field.owner()];
                    let name = class_member_name(&asm[class.name()], &escape_nonfn_name(&asm[field.name()]));
                    format!("&{name}")
                }
                DataTarget::Function(mref) => mref_to_name(&asm[*mref], asm),
                DataTarget::Bytes(bytes) => format!("c_{}", encode(bytes.inner() as u64)),
            };
            let value = match into {
                0 => format!("(void*){address}"),
                into => format!("(void*)((char*){address} + {into})"),
            };
            members.push((format!("void* p{offset}"), Some(value)));
            at = offset + 8;
        }
        bytes_member(&mut members, at, data.bytes.len());
        let fields: String = members.iter().map(|(member, _)| format!("{member}; ")).collect();
        let constant = if data.writable { "" } else { "const " };
        writeln!(
            type_defs,
            "struct RCL_LAYOUT({align}) rcl_data_{fname} {{ {fields}}};\n{storage} {constant}struct rcl_data_{fname} {fname};",
            align = data.align
        )?;
        let values: String = (members.iter())
            .filter_map(|(member, value)| Some((member, value.as_ref()?)))
            .map(|(member, value)| {
                let name = member.split([' ', '[']).nth(1).unwrap();
                format!(".{name} = {value}, ")
            })
            .collect();
        // A static that starts as zeroes is defined by its declaration.
        if values.is_empty() {
            return Ok(());
        }
        let kind = match (data.writable, pointers.is_empty()) {
            (true, _) => ".data",
            (false, true) => ".rodata",
            (false, false) => ".data.rel.ro",
        };
        let section = self.section(kind);
        writeln!(
            self.data_defs,
            "{section}{storage} {constant}struct rcl_data_{fname} {fname} = {{ {values}}};"
        )
    }
    /// How a function of an assembly compiled on its own is seen by the other objects, as the words that go
    /// before its declaration and its definition.
    fn storage(&self, asm: &Assembly, def: &MethodDef) -> &'static str {
        if !self.unit {
            return "";
        }
        let own = [
            super::asm::CCTOR,
            super::asm::TCCTOR,
            super::asm::USER_INIT,
            super::asm::ENTRYPOINT,
        ];
        // A vector operation is a few lines that hand their operands' addresses to the header's function: the
        // header says how a compiler that can writes both in place of the call (`RCL_INLINE`).
        let name = &asm[def.name()];
        if *def.access() == crate::Access::Private && (name.starts_with("simd_") || name.starts_with("rcl_llvm_x86_")) {
            return "RCL_INLINE ";
        }
        // Only a function of the crate itself has a name another object can know.
        if *def.access() == crate::Access::Private
            || &asm[asm[def.class()].name()] != super::asm::MAIN_MODULE
            || asm.is_internal(def.name())
            || own.contains(&&asm[def.name()])
        {
            // A function the compiler gives each unit a copy of is one it means to be written in place of its
            // calls: an `#[inline]` function, a closure, a function only this unit calls. `inline` says so to
            // a C compiler that weighs it, which at its first level of optimisation gcc otherwise does for no
            // function but one called once. tcc writes nothing in place and is told nothing.
            if Self::is_tcc() {
                "static "
            } else {
                "static inline "
            }
        } else if asm.is_weak(def.name()) {
            "__attribute((weak)) "
        } else {
            ""
        }
    }
    /// The arguments of a call as C takes them: each by its value, and one whose type is more aligned than the
    /// stack by its address (`Assembly::passed_by_address`).
    fn call_args(
        args: &[Interned<CILNode>],
        params: &[Type],
        asm: &mut Assembly,
        locals: &[LocalDef],
        inputs: &[(Type, Option<Interned<IString>>)],
        sig: Interned<FnSig>,
    ) -> String {
        args.iter()
            .enumerate()
            .map(|(at, arg)| {
                let value =
                    Self::node_to_string_implict(asm[*arg].clone(), asm, locals, inputs, sig).unwrap();
                match params.get(at) {
                    Some(param) if asm.passed_by_address(*param).is_some() => {
                        format!("(void*)&({value})")
                    }
                    _ => value,
                }
            })
            .intersperse(",".into())
            .collect::<String>()
    }
    /// Declares a function. `symbol` is the name the linker knows it by, when that is not its C name.
    fn export_method_decl(
        asm: &Assembly,
        (mref, symbol): (&MethodRef, Option<&str>),
        method_decls: &mut impl Write,
    ) -> std::io::Result<()> {
        let method_name = mref_to_name(mref, asm);
        if method_name == "malloc" || method_name == "realloc" || method_name == "free" {
            return Ok(());
        }
        let output = c_tpe(mref.output(asm), asm);
        let mut inputs = mref
            .stack_inputs(asm)
            .iter()
            .map(|i| param_c_type(*i, asm))
            .intersperse(",".into())
            .collect::<String>();
        if mref.kind() == MethodKind::Constructor {
            let owner = nonvoid_c_type(Type::ClassRef(mref.class()), asm);
            inputs = format!("{owner},{inputs}")
        }
        match symbol {
            Some(symbol) => writeln!(method_decls, "{output} {method_name}({inputs}) __asm__(\"{symbol}\");"),
            None => writeln!(method_decls, "{output} {method_name}({inputs});"),
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn binop_to_string(
        lhs: CILNode,
        rhs: CILNode,
        op: BinOp,
        tpe: Type,
        asm: &mut Assembly,
        locals: &[LocalDef],
        inputs: &[(Type, Option<Interned<IString>>)],
        sig: Interned<FnSig>,
    ) -> Result<String, TypeCheckError> {
        if let Type::Int(Int::I128 | Int::U128) = tpe {
            let rhs_tpe = rhs.typecheck(sig, locals, asm)?;
            let lhs = Self::node_to_string(lhs, asm, locals, inputs, sig)?;
            let rhs = Self::node_to_string(rhs, asm, locals, inputs, sig)?;
            return Ok(wide_binop(&lhs, tpe, &rhs, rhs_tpe, op));
        }
        let lhs = Self::node_to_string(lhs, asm, locals, inputs, sig)?;
        let rhs = Self::node_to_string(rhs, asm, locals, inputs, sig)?;
        Ok(match op {
            BinOp::Add => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => format!(
                    "({tpe}*)((uint8_t*)({lhs}) + (uintptr_t)({rhs}))",
                    tpe = c_tpe(asm[type_idx], asm)
                ),
                Type::FnPtr(_) => format!("({lhs}) + ({rhs})"),
                Type::Float(_) => format!("({lhs}) + ({rhs})"),
                Type::Int(Int::ISize) => {
                    format!("(intptr_t)((uintptr_t)({lhs}) + (uintptr_t)({rhs}))")
                }
                Type::Int(Int::I64) => format!("(int64_t)((uint64_t)({lhs}) + (uint64_t)({rhs}))"),
                Type::Int(Int::I32) => format!("(int32_t)((uint32_t)({lhs}) + (uint32_t)({rhs}))"),
                Type::Int(Int::I16) => format!("(int16_t)((uint16_t)({lhs}) + (uint16_t)({rhs}))"),
                Type::Int(Int::I8) => format!("(int8_t)((uint8_t)({lhs}) + (uint8_t)({rhs}))"),
                // C does arithmetic on anything narrower than `int` in `int`: without the cast back, 0 - 2 in
                // `uint8_t` is -2 and not 254 to whatever reads the result before it is stored.
                Type::Int(Int::U8) => format!("(uint8_t)(({lhs}) + ({rhs}))"),
                Type::Int(Int::U16) => format!("(uint16_t)(({lhs}) + ({rhs}))"),
                Type::Int(_) => format!("({lhs}) + ({rhs})"),
                _ => todo!("can't add {}", tpe.mangle(asm)),
            },
            BinOp::Eq => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) == (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) == ({rhs})"),
                Type::Bool | Type::Float(_) | Type::Int(_) => format!("({lhs}) == ({rhs})"),
                _ => todo!(),
            },
            BinOp::Sub => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => format!(
                    "({tpe}*)((uint8_t*)({lhs}) - (uintptr_t)({rhs}))",
                    tpe = c_tpe(asm[type_idx], asm)
                ),
                Type::FnPtr(_) => format!("({lhs}) - ({rhs})"),
                Type::Int(Int::I64) => {
                    format!("(int64_t)((uint64_t)({lhs}) - (uint64_t)({rhs}))")
                }
                Type::Int(Int::I32) => {
                    format!("(int32_t)((uint32_t)({lhs}) - (uint32_t)({rhs}))")
                }
                Type::Int(Int::I16) => {
                    format!("(int16_t)((uint16_t)({lhs}) - (uint16_t)({rhs}))")
                }
                Type::Int(Int::I8) => {
                    format!("(int8_t)((uint8_t)({lhs}) - (uint8_t)({rhs}))")
                }
                Type::Int(Int::ISize) => {
                    format!("(intptr_t)((uintptr_t)({lhs}) - (uintptr_t)({rhs}))")
                }
                Type::Int(Int::U8) => format!("(uint8_t)(({lhs}) - ({rhs}))"),
                Type::Int(Int::U16) => format!("(uint16_t)(({lhs}) - ({rhs}))"),
                Type::Float(_) | Type::Int(_) => format!("({lhs}) - ({rhs})"),
                _ => todo!(),
            },
            BinOp::Mul => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => format!(
                    "({tpe}*)((uint8_t*)({lhs}) * (uintptr_t)({rhs}))",
                    tpe = c_tpe(asm[type_idx], asm)
                ),
                Type::FnPtr(_) => format!("({lhs}) * ({rhs})"),
                Type::Float(_) => format!("({lhs}) * ({rhs})"),
                Type::Int(int) => match int {
                    // Signed multiply is seemingly equivalent to unsigned multiply, looking at the assembly: TODO: check this.
                    Int::I8 => format!("(int8_t)((uint8_t)({lhs}) * (uint8_t)({rhs}))"),
                    Int::I16 => {
                        format!("(int16_t)(uint16_t)(((uint32_t)({lhs})) * ((uint32_t)({rhs})))")
                    }
                    Int::I32 => format!("(int32_t)((uint32_t)({lhs}) * (uint32_t)({rhs}))"),
                    Int::I64 => format!("(int64_t)((uint64_t)({lhs}) * (uint64_t)({rhs}))"),
                    Int::ISize => format!("(intptr_t)((uintptr_t)({lhs}) * (uintptr_t)({rhs}))"),
                    Int::U16 => format!("(uint16_t)(((uint32_t)({lhs})) * ((uint32_t)({rhs})))"),
                    Int::U8 => format!("(uint8_t)(({lhs}) * ({rhs}))"),
                    _ => format!("({lhs}) * ({rhs})"),
                },
                _ => todo!(),
            },
            BinOp::Lt => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) < (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) < ({rhs})"),
                Type::Bool | Type::Float(_) | Type::Int(_) => format!("({lhs}) < ({rhs})"),
                _ => todo!(),
            },
            BinOp::LtUn => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) < (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) < ({rhs})"),
                Type::Bool | Type::Int(_) => format!("({lhs}) < ({rhs})"),
                Type::Float(_) => format!("!(({lhs}) >= ({rhs}))"),
                _ => todo!(),
            },
            BinOp::Gt => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) > (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) > ({rhs})"),
                Type::Bool | Type::Float(_) | Type::Int(_) => format!("({lhs}) > ({rhs})"),
                _ => todo!(),
            },
            BinOp::GtUn => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) > (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) > ({rhs})"),
                Type::Bool | Type::Int(_) => format!("({lhs}) > ({rhs})"),
                Type::Float(_) => format!("!(({lhs}) <= ({rhs}))"),
                _ => todo!(),
            },
            BinOp::Or => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) | (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) | ({rhs})"),
                Type::Int(_) => format!("({lhs}) | ({rhs})"),
                Type::Bool => format!("({lhs}) || ({rhs})"),
                _ => todo!(),
            },
            BinOp::XOr => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) ^ (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) ^ ({rhs})"),
                Type::Int(_) => format!("({lhs}) ^ ({rhs})"),
                Type::Bool => format!("({lhs}) != ({rhs})"),
                _ => todo!(),
            },
            BinOp::And => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => {
                    format!("(void*)({lhs}) & (void*)({rhs})",)
                }
                Type::FnPtr(_) => format!("({lhs}) & ({rhs})"),
                Type::Int(_) => format!("({lhs}) & ({rhs})"),
                Type::Bool => format!("({lhs}) && ({rhs})"),
                _ => todo!(),
            },
            BinOp::Rem | BinOp::RemUn => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => format!(
                    "({tpe}*)((void*)({lhs}) % (uintptr_t)({rhs}))",
                    tpe = c_tpe(asm[type_idx], asm)
                ),
                Type::FnPtr(_) => format!("({lhs}) % ({rhs})"),
                Type::Int(_) => format!("({lhs}) % ({rhs})"),
                Type::Float(flt) => match flt {
                    super::Float::F16 => todo!(),
                    super::Float::F32 => format!("fmodf(({lhs}),({rhs}))"),
                    super::Float::F64 => format!("fmod(({lhs}),({rhs}))"),
                    super::Float::F128 => todo!(),
                },
                // TODO: reminder of a bool can only be false or a segfault. Is this a valid operation?
                Type::Bool => "false".into(),

                _ => todo!("can't rem {tpe:?}"),
            },
            BinOp::Shl => match tpe {
                // Signed shift is equivalent to Rust unsinged shift, but it is well defined in C
                Type::Int(Int::I8) => format!("(int8_t)((uint8_t)({lhs}) << ({rhs}))"),
                Type::Int(Int::I16) => format!("(int16_t)((uint16_t)({lhs}) << ({rhs}))"),
                Type::Int(Int::I32) => format!("(int32_t)((uint32_t)({lhs}) << ({rhs}))"),
                Type::Int(Int::I64) => format!("(int64_t)((uint64_t)({lhs}) << ({rhs}))"),
                Type::Int(Int::ISize) => format!("(intptr_t)((uintptr_t)({lhs}) << ({rhs}))"),
                Type::Int(Int::U8) => format!("(uint8_t)(({lhs}) << ({rhs}))"),
                Type::Int(Int::U16) => format!("(uint16_t)(({lhs}) << ({rhs}))"),
                Type::Int(_) => format!("({lhs}) << ({rhs})"),
                _ => todo!("can't shl {tpe:?}"),
            },
            BinOp::Shr | BinOp::ShrUn => match tpe {
                Type::Int(_) => format!("({lhs}) >> ({rhs})"),
                _ => todo!("can't shr {tpe:?}"),
            },
            BinOp::DivUn | BinOp::Div => match tpe {
                Type::Ptr(type_idx) | Type::Ref(type_idx) => format!(
                    "({tpe}*)((void*)({lhs}) / (uintptr_t)({rhs}))",
                    tpe = c_tpe(asm[type_idx], asm)
                ),
                Type::FnPtr(_) => format!("({lhs}) / ({rhs})"),
                Type::Float(_) | Type::Int(_) => format!("({lhs}) / ({rhs})"),
                _ => todo!(),
            },
        })
    }
    /// Equivalent to `node_to_string`, except prsent in an enviroment where types can be infered.
    /// Eg. In a function call like this `foo((uintptr_t)5)` the cast can be safely ommited.
    fn node_to_string_implict(
        node: CILNode,
        asm: &mut Assembly,
        locals: &[LocalDef],
        inputs: &[(Type, Option<Interned<IString>>)],
        sig: Interned<FnSig>,
    ) -> Result<String, TypeCheckError> {
        match node {
            CILNode::PtrCast(ref src_node, ref target)
                if matches!(target.as_ref(), PtrCastRes::Ptr(_)) =>
            {
                let Type::Ptr(ptr) = asm[*src_node].clone().typecheck(sig, locals, asm)? else {
                    return Self::node_to_string(node, asm, locals, inputs, sig);
                };
                let Type::Void = asm[ptr] else {
                    return Self::node_to_string(node, asm, locals, inputs, sig);
                };
                Self::node_to_string(asm[*src_node].clone(), asm, locals, inputs, sig)
            }
            CILNode::Const(cst) => Ok(match cst.as_ref() {
                Const::ByteBuffer { data, tpe: _ } => {
                    format!("c_{}", encode(data.inner() as u64))
                }
                Const::I8(v) => format!("{v}"),
                Const::I16(v) => format!("{v}"),
                Const::I32(v) => format!("{v}"),
                Const::I64(v) => format!("((int64_t)0x{v:x}L)"),
                Const::I128(v) => wide_const(*v as u128, Int::I128),
                Const::ISize(v) => format!("(intptr_t)0x{v:x}L"),
                // For u8 and u16, using hex makes no sense(uses more chars)
                Const::U8(v) => format!("{v}"),
                Const::U16(v) => format!("{v}"),
                Const::U32(v) => format!("{v}"),
                Const::U64(v) => format!("0x{v:x}uL"),
                Const::U128(v) => wide_const(*v, Int::U128),
                Const::USize(v) => {
                    if *v < u32::MAX as u64 {
                        format!("{v}")
                    } else {
                        format!("0x{v:x}uL")
                    }
                }
                Const::PlatformString(string_idx) => format!("{:?}", &asm[*string_idx]),
                Const::Bool(val) => {
                    if *val {
                        "true".into()
                    } else {
                        "false".into()
                    }
                }
                Const::F32(hashable_f32) => {
                    if !hashable_f32.0.is_nan() {
                        format!("{:?}f", hashable_f32.0)
                    } else {
                        format!("rcl_f32_from_bits(0x{:x}u)", hashable_f32.0.to_bits())
                    }
                }
                Const::F64(hashable_f64) => {
                    if !hashable_f64.0.is_nan() {
                        format!("{:?}", hashable_f64.0)
                    } else {
                        format!("rcl_f64_from_bits(0x{:x}uLL)", hashable_f64.0.to_bits())
                    }
                }
                Const::Null(class_ref_idx) => todo!(),
            }),
            _ => Self::node_to_string(node, asm, locals, inputs, sig),
        }
    }
    fn node_to_string(
        node: CILNode,
        asm: &mut Assembly,
        locals: &[LocalDef],
        inputs: &[(Type, Option<Interned<IString>>)],
        sig: Interned<FnSig>,
    ) -> Result<String, TypeCheckError> {
        Ok(match node {
            CILNode::Const(cst) => match cst.as_ref() {
                Const::ByteBuffer { data, tpe } => format!(
                    "(({tpe}*)c_{})",
                    encode(data.inner() as u64),
                    tpe = c_tpe(asm[*tpe], asm)
                ),
                Const::I8(v) => format!("(int8_t)0x{v:x}"),
                Const::I16(v) => format!("(int16_t)0x{v:x}"),
                Const::I32(v) => format!("((int32_t)0x{v:x})"),
                Const::I64(v) => format!("((int64_t)0x{v:x}L)"),
                Const::I128(v) => wide_const(*v as u128, Int::I128),
                Const::ISize(v) => format!("(intptr_t)0x{v:x}L"),
                // For u8 and u16, using hex makes no sense(uses more chars)
                Const::U8(v) => format!("(uint8_t){v}"),
                Const::U16(v) => format!("(uint16_t){v}"),
                Const::U32(v) => format!("{v}u"),
                Const::U64(v) => format!("0x{v:x}uL"),
                Const::U128(v) => wide_const(*v, Int::U128),
                Const::USize(v) => format!("(uintptr_t)0x{v:x}uL"),
                Const::PlatformString(string_idx) => format!("{:?}", &asm[*string_idx]),
                Const::Bool(val) => {
                    if *val {
                        "true".into()
                    } else {
                        "false".into()
                    }
                }
                Const::F32(hashable_f32) => {
                    if !hashable_f32.0.is_nan() {
                        format!("{:?}f", hashable_f32.0)
                    } else {
                        format!("rcl_f32_from_bits(0x{:x}u)", hashable_f32.0.to_bits())
                    }
                }
                Const::F64(hashable_f64) => {
                    if !hashable_f64.0.is_nan() {
                        format!("{:?}", hashable_f64.0)
                    } else {
                        format!("rcl_f64_from_bits(0x{:x}uLL)", hashable_f64.0.to_bits())
                    }
                }
                Const::Null(class_ref_idx) => todo!(),
            },
            CILNode::BinOp(lhs, rhs, bin_op) => {
                let tpe = asm[lhs].clone().typecheck(sig, locals, asm)?;
                Self::binop_to_string(
                    asm[lhs].clone(),
                    asm[rhs].clone(),
                    bin_op,
                    tpe,
                    asm,
                    locals,
                    inputs,
                    sig,
                )?
            }
            CILNode::UnOp(node_idx, ref un_op) => match un_op {
                super::cilnode::UnOp::Not => {
                    let tpe = asm[node_idx].clone().typecheck(sig, locals, asm)?;
                    let value =
                        Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?;
                    match tpe {
                        Type::Int(wide @ (Int::I128 | Int::U128)) => {
                            format!("{}_NOT({value})", wide_prefix(wide))
                        }
                        // `~` gives an `int` for these: all the bits above the type's own are set.
                        Type::Int(Int::U8) => format!("(uint8_t)(~({value}))"),
                        Type::Int(Int::U16) => format!("(uint16_t)(~({value}))"),
                        _ => format!("~({value})"),
                    }
                }
                super::cilnode::UnOp::Neg => {
                    let tpe = node.typecheck(sig, locals, asm)?;
                    match tpe {
                        Type::Ptr(_) | Type::Ref(_) => format!(
                            "-({})",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::FnPtr(_) => format!(
                            "-({})",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Float(_) => format!(
                            "-({})",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::I8) => format!(
                            "(int8_t)(0 - ((uint8_t)({})))",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::I16) => format!(
                            "(int16_t)(0 - ((uint16_t)({})))",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::I32) => format!(
                            "(int32_t)(0 - ((uint32_t)({})))",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::I64) => format!(
                            "(int64_t)(0 - ((uint64_t)({})))",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::I128) => format!(
                            "RCL_I128_NEG({})",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(Int::ISize) => format!(
                            "(intptr_t)(0 - ((uintptr_t)({})))",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        Type::Int(_) => format!(
                            "-({})",
                            Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                        ),
                        _ => todo!("can't neg {}", tpe.mangle(asm)),
                    }
                }
            },
            CILNode::LdLoc(loc) => local_name(locals, asm, loc),
            CILNode::LdArg(arg) => arg_place(inputs, asm, arg),
            CILNode::LdArgA(arg) => format!("&{}", arg_place(inputs, asm, arg)),
            CILNode::LdLocA(loc) => format!("&{}", local_name(locals, asm, loc),),
            CILNode::Call(info) => {
                let (method, args, _is_pure) = info.as_ref();
                let method = asm[*method].clone();
                let params = method.stack_inputs(asm).to_vec();
                let builtin = (method.class() == *asm.main_module())
                    .then(|| asm[method.name()].to_string())
                    .unwrap_or_default();
                match args[..] {
                    // A choice of two integers is C's own choice: nothing is called, and its operands do nothing
                    // but give a value.
                    [first, second, choice] if builtin.starts_with("select_") => {
                        let [first, second, choice] = [first, second, choice].map(|arg| {
                            Self::node_to_string_implict(asm[arg].clone(), asm, locals, inputs, sig)
                        });
                        return Ok(format!("(({}) ? ({}) : ({}))", choice?, first?, second?));
                    }
                    // The bytes of one type read as another: a union of the two that lives for the expression,
                    // where a function was called. A type passed by its address, or one only some compilers
                    // have, keeps the function.
                    [value] if builtin == "transmute" => {
                        let (source, target) = (params[0], method.output(asm));
                        let plain = |tpe: Type| {
                            !matches!(tpe, Type::Void | Type::SIMDVector(_))
                                && asm.passed_by_address(tpe).is_none()
                        };
                        if plain(source) && plain(target) {
                            let (source, target) = (c_tpe(source, asm), c_tpe(target, asm));
                            let value = Self::node_to_string_implict(
                                asm[value].clone(),
                                asm,
                                locals,
                                inputs,
                                sig,
                            )?;
                            return Ok(format!(
                                "({{ union {{ {source} from; {target} to; }} rcl_t; rcl_t.from = ({value}); rcl_t.to; }})"
                            ));
                        }
                    }
                    // A pair made of its two parts, the result of arithmetic with the word that says whether it
                    // left the range, or a pointer with its length: a value that lives for the expression and is
                    // given its two fields, where a function was called.
                    [first, second] if builtin == "ovf_check_tuple" || builtin == "create_slice" => {
                        let pair = method.output(asm);
                        if let (Some(class), None) = (pair.as_class_ref(), asm.passed_by_address(pair)) {
                            let names = if builtin == "create_slice" {
                                [crate::DATA_PTR, crate::METADATA]
                            } else {
                                ["Item1", "Item2"]
                            };
                            let [first_field, second_field] = names.map(|name| member(asm, class, name));
                            let [first, second] = [first, second].map(|arg| {
                                Self::node_to_string_implict(asm[arg].clone(), asm, locals, inputs, sig)
                            });
                            return Ok(format!(
                                "({{ {pair} rcl_t; rcl_t.{first_field} = ({}); rcl_t.{second_field} = ({}); rcl_t; }})",
                                first?,
                                second?,
                                pair = c_tpe(pair, asm),
                            ));
                        }
                    }
                    // A fat pointer written to where an address says, for that address: the two stores, where a
                    // function was called.
                    [place, data, metadata] if builtin == "store_fat_ptr" => {
                        if let Type::Ptr(fat) = params[0] {
                            if let Some(class) = asm[fat].as_class_ref() {
                                let fields = [crate::DATA_PTR, crate::METADATA].map(|name| member(asm, class, name));
                                let [place, data, metadata] = [place, data, metadata].map(|arg| {
                                    Self::node_to_string_implict(asm[arg].clone(), asm, locals, inputs, sig)
                                });
                                // Both parts are worked out before either is written, as a function's arguments
                                // are: one may be read from the place that is written.
                                return Ok(format!(
                                    "({{ {fat}* rcl_p = ({}); __typeof__(rcl_p->{d}) rcl_d = ({}); \
                                     __typeof__(rcl_p->{m}) rcl_m = ({}); rcl_p->{d} = rcl_d; rcl_p->{m} = rcl_m; rcl_p; }})",
                                    place?,
                                    data?,
                                    metadata?,
                                    fat = c_tpe(asm[fat], asm),
                                    d = fields[0],
                                    m = fields[1],
                                ));
                            }
                        }
                    }
                    _ => (),
                }
                let call_args = Self::call_args(args, &params, asm, locals, inputs, sig);
                let method_name = mref_to_name(&method, asm);
                format!("{method_name}({call_args})")
            }
            CILNode::IntCast {
                input,
                target,
                extend,
            } => {
                let input_tpe = asm[input].clone().typecheck(sig, locals, asm)?;
                let input = Self::node_to_string(asm[input].clone(), asm, locals, inputs, sig)?;
                // A 128-bit value is narrowed from its low 64 bits.
                let input = match input_tpe {
                    Type::Int(Int::I128 | Int::U128)
                        if !matches!(target, Int::I128 | Int::U128) =>
                    {
                        format!("RCL_128_LO64({input})")
                    }
                    _ => input,
                };
                match (target, extend) {
                    (Int::U8, ExtendKind::ZeroExtend) => format!("(uint8_t)({input})"),
                    (Int::U8, ExtendKind::SignExtend) => todo!(),
                    (Int::U16, ExtendKind::ZeroExtend) => format!("(uint16_t)({input})"),
                    (Int::U16, ExtendKind::SignExtend) => todo!(),
                    (Int::U32, ExtendKind::ZeroExtend) => format!("(uint32_t)({input})"),
                    (Int::U32, ExtendKind::SignExtend) => format!("(uint32_t)(int32_t)({input})"),
                    (Int::U64, ExtendKind::ZeroExtend) => format!("(uint64_t)({input})"),
                    (Int::U64, ExtendKind::SignExtend) => format!("(uint64_t)(int64_t)({input})"),
                    // As the C cast this used to be: the input's own type says how it is extended.
                    (Int::U128, ExtendKind::ZeroExtend) => widen(&input, input_tpe, Int::U128),
                    (Int::U128 | Int::I128, ExtendKind::SignExtend) => {
                        extend_to_wide(&input, input_tpe, target, true)
                    }
                    (Int::I128, ExtendKind::ZeroExtend) => {
                        extend_to_wide(&input, input_tpe, target, false)
                    }
                    (Int::USize, ExtendKind::ZeroExtend) => format!("(uintptr_t)({input})"),
                    (Int::USize, ExtendKind::SignExtend) => {
                        format!("(uintptr_t)(intptr_t)({input})")
                    }
                    (Int::I8, ExtendKind::ZeroExtend) => format!("(int8_t)({input})"),
                    (Int::I8, ExtendKind::SignExtend) => format!("(int8_t)({input})"),
                    (Int::I16, ExtendKind::ZeroExtend) => todo!(),
                    (Int::I16, ExtendKind::SignExtend) => format!("(int16_t)({input})"),
                    (Int::I32, ExtendKind::ZeroExtend) => format!("(int32_t)(uint32_t)({input})"),
                    (Int::I32, ExtendKind::SignExtend) => format!("(int32_t)({input})"),
                    (Int::I64, ExtendKind::ZeroExtend) => format!("(int64_t)(uint64_t)({input})"),
                    (Int::I64, ExtendKind::SignExtend) => format!("(int64_t)({input})"),
                    (Int::ISize, ExtendKind::ZeroExtend) => {
                        format!("(intptr_t)(uintptr_t)({input})")
                    }
                    (Int::ISize, ExtendKind::SignExtend) => format!("(intptr_t)({input})"),
                }
            }
            CILNode::FloatCast {
                input,
                target,
                is_signed,
            } => {
                let input_tpe = asm[input].clone().typecheck(sig, locals, asm)?;
                let input = Self::node_to_string(asm[input].clone(), asm, locals, inputs, sig)?;
                match (target, input_tpe) {
                    (super::Float::F16 | super::Float::F128, _) => todo!(),
                    (super::Float::F32, Type::Int(wide @ (Int::I128 | Int::U128))) => {
                        format!("{}_TO_F32({input})", wide_prefix(wide))
                    }
                    (super::Float::F64, Type::Int(wide @ (Int::I128 | Int::U128))) => {
                        format!("{}_TO_F64({input})", wide_prefix(wide))
                    }
                    (super::Float::F32, _) => format!("(float)({input})"),
                    (super::Float::F64, _) => format!("(double)({input})"),
                }
            }
            CILNode::RefToPtr(node_idx) => {
                Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
            }
            CILNode::PtrCast(node_idx, ptr_cast_res) => {
                let node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?;
                match ptr_cast_res.as_ref() {
                    PtrCastRes::Ptr(type_idx) | PtrCastRes::Ref(type_idx) => {
                        format!("({tpe}*)({node})", tpe = c_tpe(asm[*type_idx], asm),)
                    }
                    PtrCastRes::FnPtr(_) => format!("(void*)({node})"),
                    PtrCastRes::USize => format!("(uintptr_t)({node})"),
                    PtrCastRes::ISize => format!("(intptr_t)({node})"),
                }
            }
            CILNode::LdFieldAddress { addr, field } => {
                let addr = asm[addr].clone();
                let addr = Self::node_to_string(addr, asm, locals, inputs, sig)?;
                let field = asm[field];
                let name = escape_nonfn_name(&asm[field.name()]);
                if asm
                    .class_ref_to_def(field.owner())
                    .is_some_and(|tpe| asm[tpe].has_nonveralpping_layout())
                {
                    format!("&({addr})->{name}")
                } else {
                    format!("&({addr})->{name}.f")
                }
            }
            CILNode::LdField { addr, field } => {
                let addr_node = asm[addr].clone();
                let addr_tpe = addr_node.typecheck(sig, locals, asm)?;
                let addr_str = Self::node_to_string(addr_node, asm, locals, inputs, sig)?;
                let field = asm[field];
                let name = escape_nonfn_name(&asm[field.name()]);
                match addr_tpe {
                    Type::Ref(_) | Type::Ptr(_) => {
                        if asm
                            .class_ref_to_def(field.owner())
                            .is_some_and(|tpe| asm[tpe].has_nonveralpping_layout())
                        {
                            format!("({addr_str})->{name}")
                        } else {
                            format!("({addr_str})->{name}.f")
                        }
                    }
                    Type::ClassRef(_) => {
                        if asm
                            .class_ref_to_def(field.owner())
                            .is_some_and(|tpe| asm[tpe].has_nonveralpping_layout())
                        {
                            match asm[addr] {
                                CILNode::LdLoc(loc) => {
                                    format!("{loc}.{name}", loc = local_name(locals, asm, loc))
                                }
                                CILNode::LdField { .. } => format!("{addr_str}.{name}"),
                                _ => format!("({addr_str}).{name}"),
                            }
                        } else {
                            format!("({addr_str}).{name}.f")
                        }
                    }
                    _ => panic!(),
                }
            }
            CILNode::LdInd {
                addr,
                tpe,
                volatile,
            } => {
                if volatile {
                    if matches!(asm[tpe], Type::Ptr(_) | Type::Ref(_)) {
                        format!(
                            "(({tpe})*(volatile size_t*)({addr}))",
                            tpe = c_tpe(asm[tpe], asm),
                            addr =
                                Self::node_to_string(asm[addr].clone(), asm, locals, inputs, sig)?
                        )
                    } else {
                        format!(
                            "*(volatile {tpe}*)({addr})",
                            tpe = c_tpe(asm[tpe], asm),
                            addr =
                                Self::node_to_string(asm[addr].clone(), asm, locals, inputs, sig)?
                        )
                    }
                } else {
                    format!(
                        "*({addr})",
                        addr = Self::node_to_string(asm[addr].clone(), asm, locals, inputs, sig)?
                    )
                }
            }
            // C has no size for `void`, and Rust has one for a type with no bytes.
            CILNode::SizeOf(type_idx) if asm[type_idx] == Type::Void => "0".into(),
            CILNode::SizeOf(type_idx) => format!("sizeof({tpe})", tpe = c_tpe(asm[type_idx], asm)),
            CILNode::GetException => "global_uwnind_exception".to_owned(),
            CILNode::IsInst(node_idx, type_idx) => "true".into(),
            CILNode::CheckedCast(node_idx, type_idx) => {
                Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
            }
            CILNode::CallI(info) => {
                let (fn_ptr, fn_ptr_sig, args) = info.as_ref();
                let fn_ptr_sig = asm[*fn_ptr_sig].clone();
                let call_args =
                    Self::call_args(args, fn_ptr_sig.inputs(), asm, locals, inputs, sig);
                let ret = c_tpe(*fn_ptr_sig.output(), asm);
                let args = fn_ptr_sig
                    .inputs()
                    .iter()
                    .map(|i| param_c_type(*i, asm))
                    .intersperse(",".into())
                    .collect::<String>();
                let fn_ptr = Self::node_to_string(asm[*fn_ptr].clone(), asm, locals, inputs, sig)?;
                format!("((*({ret}(*)({args}))({fn_ptr})))({call_args})")
            }
            CILNode::LocAlloc { size } => format!(
                "((uint8_t*)alloca({}))",
                Self::node_to_string(asm[size].clone(), asm, locals, inputs, sig)?
            ),
            CILNode::LdStaticField(static_field_idx) => {
                let field = asm[static_field_idx];
                let class = asm[field.owner()].clone();
                let fname =
                    class_member_name(&asm[class.name()], &escape_nonfn_name(&asm[field.name()]));
                if is_data_static(asm, &field) {
                    format!("(*({}*)&{fname})", nonvoid_c_type(field.tpe(), asm))
                } else {
                    fname.to_string()
                }
            }
            CILNode::LdStaticFieldAddress(static_field_idx) => {
                let field = asm[static_field_idx];
                let class = asm[field.owner()].clone();
                let fname =
                    class_member_name(&asm[class.name()], &escape_nonfn_name(&asm[field.name()]));
                if is_data_static(asm, &field) {
                    format!("(({}*)&{fname})", nonvoid_c_type(field.tpe(), asm))
                } else {
                    format!("&{}", fname)
                }
            }
            CILNode::LdFtn(method) => mref_to_name(&asm[method], asm),
            CILNode::LdTypeToken(type_idx) => format!("{}", type_idx.as_bimap_index()),
            //TODO: ld len is not really supported in C, and is only there due to the argc emulation.
            CILNode::LdLen(node_idx) => format!(
                "ld_len({arr})",
                arr = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
            ),
            // TODO: loc alloc aligned does not respect the aligement ATM.
            CILNode::LocAllocAlgined { tpe, align } => {
                format!(
                    "({tpe}*)(alloca(sizeof({tpe})))",
                    tpe = c_tpe(asm[tpe], asm)
                )
            }
            //TODO: ld elem ref is not really supported in C, and is only there due to the argc emulation.
            CILNode::LdElelemRef { array, index } => {
                let tpe = node.typecheck(sig, locals, asm)?;
                let array = Self::node_to_string(asm[array].clone(), asm, locals, inputs, sig)?;
                let index = Self::node_to_string(asm[index].clone(), asm, locals, inputs, sig)?;
                format!("({array})[{index}]")
            }
            CILNode::UnboxAny { object, tpe } => format!(
                "({object})",
                object = Self::node_to_string(asm[object].clone(), asm, locals, inputs, sig)?
            ),
        })
    }
    fn root_to_string(
        &mut self,
        root: CILRoot,
        asm: &mut Assembly,
        locals: &[LocalDef],
        inputs: &[(Type, Option<Interned<IString>>)],
        sig: Interned<FnSig>,
        next: Option<BlockId>,
        is_handler: bool,
        has_handler: bool,
    ) -> Result<String, TypeCheckError> {
        Ok(match root {
            CILRoot::StLoc(id, node_idx) => {
                let name = local_name(locals, asm, id);
                if let CILNode::LocAllocAlgined { tpe, align } = asm[node_idx] {
                    return Ok(format!(
                        "loc_alloc_aligned({name},{tpe},{align},t{hash})",
                        tpe = c_tpe(asm[tpe], asm),
                        hash = encode(asm.alloc_root(root).as_bimap_index().get() as u64)
                    ));
                }
                return Ok(format!(
                    "{name} = {node};",
                    node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?,
                ));
            }
            CILRoot::StArg(arg, node_idx) => format!(
                "{place} = {node};",
                node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?,
                place = arg_place(inputs, asm, arg),
            ),
            CILRoot::Ret(node_idx) => format!(
                "return {node};",
                node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
            ),
            CILRoot::Pop(node_idx) => format!(
                "{node};",
                node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
            ),
            CILRoot::Throw(node_idx) => {
                if matches!(asm[node_idx], CILNode::Const(_)) {
                    format!(
                        "eprintf(\"An error was encoutrered in %s, at %s:%d\\n\",__func__,__FILE__,__LINE__);eprintf(\"%s\\n\",{node}); abort();",
                        node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                    )
                } else {
                    format!(
                        "RUST_THROW({});",
                        Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?
                    )
                }
            }
            CILRoot::VoidRet => "return;".into(),
            CILRoot::Break => "".into(),
            CILRoot::Nop => "".into(),
            CILRoot::Branch(binfo) => {
                let (target, sub_target, cond) = binfo.as_ref();
                //let target = if *sub_target != 0 { sub_target } else { target };
                let label = branch_cond_to_name(*target, *sub_target, has_handler, is_handler);
                let Some(cond) = cond else {
                    if next == Some(*target) && *sub_target == 0 {
                        return Ok("".into());
                    } else {
                        return Ok(format!("goto {label};"));
                    }
                };
                // A 128-bit value is compared by the `RCL_*` macros, anything else by the C operators.
                let truth = |node_idx: Interned<CILNode>, asm: &mut Assembly| -> Result<String, TypeCheckError> {
                    let tpe = asm[node_idx].clone().typecheck(sig, locals, asm)?;
                    let node = Self::node_to_string(asm[node_idx].clone(), asm, locals, inputs, sig)?;
                    Ok(match tpe {
                        Type::Int(Int::I128 | Int::U128) => format!(
                            "!RCL_U128_EQ({}, RCL_U128_C(0, 0))",
                            widen(&node, tpe, Int::U128)
                        ),
                        _ => node,
                    })
                };
                let compare = |lhs: Interned<CILNode>,
                               rhs: Interned<CILNode>,
                               op: &str,
                               asm: &mut Assembly|
                 -> Result<String, TypeCheckError> {
                    let lhs_tpe = asm[lhs].clone().typecheck(sig, locals, asm)?;
                    let rhs_tpe = match lhs_tpe {
                        Type::Int(Int::I128 | Int::U128) => {
                            asm[rhs].clone().typecheck(sig, locals, asm)?
                        }
                        _ => lhs_tpe,
                    };
                    let lhs = Self::node_to_string(asm[lhs].clone(), asm, locals, inputs, sig)?;
                    let rhs = Self::node_to_string(asm[rhs].clone(), asm, locals, inputs, sig)?;
                    let Some(wide) = wide_kind(lhs_tpe, rhs_tpe) else {
                        return Ok(format!("({lhs}) {op} ({rhs})"));
                    };
                    let prefix = wide_prefix(wide);
                    let lhs = widen(&lhs, lhs_tpe, wide);
                    let rhs = widen(&rhs, rhs_tpe, wide);
                    Ok(match op {
                        "==" => format!("{prefix}_EQ({lhs}, {rhs})"),
                        "!=" => format!("!{prefix}_EQ({lhs}, {rhs})"),
                        "<" => format!("{prefix}_LT({lhs}, {rhs})"),
                        ">" => format!("{prefix}_GT({lhs}, {rhs})"),
                        "<=" => format!("!{prefix}_GT({lhs}, {rhs})"),
                        ">=" => format!("!{prefix}_LT({lhs}, {rhs})"),
                        _ => unreachable!("no comparison is written {op}"),
                    })
                };
                match cond {
                    BranchCond::True(node_idx) => {
                        format!("if({node}) goto {label};", node = truth(*node_idx, asm)?)
                    }
                    BranchCond::False(node_idx) => {
                        format!("if(!({node})) goto  {label};", node = truth(*node_idx, asm)?)
                    }
                    BranchCond::Eq(lhs, rhs) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, "==", asm)?)
                    }
                    BranchCond::Ne(lhs, rhs) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, "!=", asm)?)
                    }
                    BranchCond::Lt(lhs, rhs, _cmp_kind) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, "<", asm)?)
                    }
                    BranchCond::Gt(lhs, rhs, _cmp_kind) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, ">", asm)?)
                    }
                    BranchCond::Le(lhs, rhs, _cmp_kind) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, "<=", asm)?)
                    }
                    BranchCond::Ge(lhs, rhs, _cmp_kind) => {
                        format!("if({}) goto  {label};", compare(*lhs, *rhs, ">=", asm)?)
                    }
                }
            }
            CILRoot::SourceFileInfo {
                line_start,
                line_len,
                col_start,
                col_len,
                file,
            } => {
                if !*NO_SFI && self.source_lines {
                    self.set_sfi(line_start, file, asm)
                } else {
                    "".into()
                }
            }
            CILRoot::SetField(info) => {
                let (field, addr, value) = info.as_ref();
                let apart = overlapping_copy(asm, *addr, *value);
                let addr_str = Self::node_to_string(asm[*addr].clone(), asm, locals, inputs, sig)?;
                let value = Self::node_to_string(asm[*value].clone(), asm, locals, inputs, sig)?;
                let (before, value, after) = match apart {
                    Some(tpe) => (
                        format!("{{ {} rcl_copy = ({value}); ", c_tpe(tpe, asm)),
                        "rcl_copy".to_owned(),
                        " }",
                    ),
                    None => (String::new(), value, ""),
                };
                let field = asm[*field];
                let name = escape_nonfn_name(&asm[field.name()]);
                let store = if asm
                    .class_ref_to_def(field.owner())
                    .is_some_and(|tpe| asm[tpe].has_nonveralpping_layout())
                {
                    match asm[*addr] {
                        CILNode::LdLocA(loc) => format!(
                            "{loc}.{name} = ({value});",
                            loc = local_name(locals, asm, loc)
                        ),
                        _ => format!("({addr_str})->{name} = ({value});"),
                    }
                } else {
                    format!("({addr_str})->{name}.f = ({value});")
                };
                format!("{before}{store}{after}")
            }
            CILRoot::Call(info) => {
                let (method, args, _is_pure) = info.as_ref();
                let method = asm[*method].clone();
                let params = method.stack_inputs(asm).to_vec();
                // An element of an array set: the store, where the array's function was called.
                if let ([array, index, value], Some(element)) = (&args[..], array_set_element(asm, &method, &params)) {
                    let [array, index, value] = [array, index, value].map(|arg| {
                        Self::node_to_string_implict(asm[*arg].clone(), asm, locals, inputs, sig)
                    });
                    return Ok(format!(
                        "(({element}*)({}))[{}] = ({});",
                        array?,
                        index?,
                        value?,
                        element = c_tpe(element, asm),
                    ));
                }
                let mut call_args = Self::call_args(args, &params, asm, locals, inputs, sig);
                if method.kind() == MethodKind::Constructor {
                    let owner = nonvoid_c_type(Type::ClassRef(method.class()), asm);
                    call_args = format!("*({owner}*)malloc(sizeof({owner})),{call_args}");
                }
                let method_name = mref_to_name(&method, asm);
                format!("{method_name}({call_args});")
            }
            CILRoot::InitObj(addr, tpe) => {
                let addr = Self::node_to_string(asm[addr].clone(), asm, locals, inputs, sig)?;
                format!(
                    "memset({addr},0,sizeof({tpe}));",
                    tpe = c_tpe(asm[tpe], asm)
                )
            }
            CILRoot::StInd(info) => {
                let (addr, value, tpe, is_volitle) = info.as_ref();
                let apart = overlapping_copy(asm, *addr, *value);
                let addr = Self::node_to_string(asm[*addr].clone(), asm, locals, inputs, sig)?;
                let value = Self::node_to_string(asm[*value].clone(), asm, locals, inputs, sig)?;
                if let Some(copied) = apart {
                    return Ok(format!(
                        "{{ {} rcl_copy = ({value}); *({addr}) = rcl_copy; }}",
                        c_tpe(copied, asm)
                    ));
                }
                if *is_volitle {
                    format!(
                        "*((volatile {tpe}*)({addr})) = ({value});",
                        tpe = c_tpe(*tpe, asm)
                    )
                } else {
                    format!("*({addr}) = ({value});")
                }
            }
            CILRoot::InitBlk(blk) => {
                let (dst, val, count) = blk.as_ref();
                let dst = Self::node_to_string(asm[*dst].clone(), asm, locals, inputs, sig)?;
                let val = Self::node_to_string(asm[*val].clone(), asm, locals, inputs, sig)?;
                let count = Self::node_to_string(asm[*count].clone(), asm, locals, inputs, sig)?;
                format!("memset(({dst}),({val}),({count}));")
            }
            CILRoot::CpBlk(blk) => {
                let (dst, src, len) = blk.as_ref();
                let dst = Self::node_to_string(asm[*dst].clone(), asm, locals, inputs, sig)?;
                let src = Self::node_to_string(asm[*src].clone(), asm, locals, inputs, sig)?;
                let len = Self::node_to_string(asm[*len].clone(), asm, locals, inputs, sig)?;
                // `ptr::copy` is among what copies a block, and its two ranges may overlap: `memcpy` is then
                // undefined, and an optimising compiler that copies inline does corrupt the bytes.
                format!("memmove(({dst}),({src}),({len}));")
            }
            CILRoot::CallI(info) => {
                let (fn_ptr, fn_ptr_sig, args) = info.as_ref();
                let fn_ptr_sig = asm[*fn_ptr_sig].clone();
                let call_args =
                    Self::call_args(args, fn_ptr_sig.inputs(), asm, locals, inputs, sig);
                let ret = c_tpe(*fn_ptr_sig.output(), asm);
                let args = fn_ptr_sig
                    .inputs()
                    .iter()
                    .map(|i| param_c_type(*i, asm))
                    .intersperse(",".into())
                    .collect::<String>();
                let fn_ptr = Self::node_to_string(asm[*fn_ptr].clone(), asm, locals, inputs, sig)?;
                format!("((*({ret}(*)({args}))({fn_ptr})))({call_args});")
            }
            CILRoot::ExitSpecialRegion { target, source } => {
                if is_handler {
                    format!("h{source}_{target}: goto bb{target};")
                } else if has_handler {
                    format!("jp{source}_{target}: goto bb{target};")
                } else {
                    "".into()
                }
            }
            CILRoot::ReThrow => "RUST_RETHROW".into(),
            CILRoot::SetStaticField { field, val } => {
                let field = asm[field];
                let class = asm[field.owner()].clone();
                let fname =
                    class_member_name(&asm[class.name()], &escape_nonfn_name(&asm[field.name()]));
                let val = Self::node_to_string(asm[val].clone(), asm, locals, inputs, sig)?;
                if is_data_static(asm, &field) {
                    format!("*({}*)&{fname} = {val};", nonvoid_c_type(field.tpe(), asm))
                } else {
                    format!("{fname} = {val};")
                }
            }
            CILRoot::CpObj { src, dst, tpe } => todo!(),
            CILRoot::Unreachable(string_idx) => {
                format!("\neprintf({:?});\nabort();\n", &asm[string_idx])
            }
        })
    }
    fn export_method_def(
        &mut self,
        asm: &mut Assembly,
        def: &MethodDef,
        method_defs: &mut impl Write,
        method_decls: &mut impl Write,
    ) -> std::io::Result<()> {
        let class = &asm[def.class()];
        let class_name = escape_nonfn_name(&asm[class.name()]);
        let mname = escape_ident(&asm[def.name()]);
        // Workaround for `get_environ` - a .NET specific function, irrelevant to our use case.
        if mname == "get_environ" || mname == "malloc" || mname == "realloc" || mname == "free" {
            return Ok(());
        }
        let method_name = mref_to_name(&def.ref_to(), asm);
        let output = c_tpe(def.ref_to().output(asm), asm);
        match def.resolved_implementation(asm) {
            MethodImpl::MethodBody { blocks, locals } => (),
            MethodImpl::Extern {
                lib,
                preserve_errno,
            } => {
                if let Some(body) = asm[*lib].strip_prefix(crate::C_BODY_LIB) {
                    // A function the backend wrote in C: its parameters are A0, A1 and so on.
                    let params = (def.ref_to().stack_inputs(asm).iter().enumerate())
                        .map(|(idx, tpe)| format!("{} A{idx}", param_c_type(*tpe, asm)))
                        .intersperse(",".into())
                        .collect::<String>();
                    if self.unit && Self::compiler_of_assembly().is_some() {
                        // Each unit that holds the same assembly has the function; the program keeps one.
                        writeln!(method_decls, "{output} {method_name}({params});")?;
                        writeln!(
                            self.beside,
                            "__attribute__((weak, visibility(\"hidden\"))) {output} {method_name}({params}){{\n{body}\n}}"
                        )?;
                        return Ok(());
                    }
                    writeln!(method_decls, "static {output} {method_name}({params});")?;
                    writeln!(method_defs, "static {output} {method_name}({params}){{\n{body}\n}}")?;
                    return Ok(());
                }
                if is_header_declared(&mname) {
                    return Ok(());
                }
                let inputs = def
                    .ref_to()
                    .stack_inputs(asm)
                    .iter()
                    .map(|i| param_c_type(*i, asm))
                    .intersperse(",".into())
                    .collect::<String>();
                // A weak reference: its address is null when nothing defines the symbol. The attribute is spelled
                // without its trailing underscores, because the C library defines the usual spelling away for a
                // compiler it does not know.
                if let Some(symbol) = asm[def.name()].strip_prefix(crate::WEAK_SYMBOL_PREFIX) {
                    writeln!(
                        method_decls,
                        "void {method_name}(void) __asm__(\"{symbol}\") __attribute((weak));"
                    )?;
                    return Ok(());
                }
                let inputs = if asm[def.sig()].is_variadic() {
                    format!("{inputs},...")
                } else {
                    inputs
                };
                // The symbol is the function's own; only the C name is prefixed.
                let symbol = &asm[def.name()];
                writeln!(
                    method_decls,
                    "{output} {method_name}({inputs}) __asm__(\"{symbol}\");"
                )?;
                return Ok(());
            }
            MethodImpl::Missing => {
                let inputs = def
                    .ref_to()
                    .stack_inputs(asm)
                    .iter()
                    .enumerate()
                    .map(|(idx, i)| format!("{} A{}", param_c_type(*i, asm), idx))
                    .intersperse(",".into())
                    .collect::<String>();
                let storage = self.storage(asm, def);
                writeln!(
                    method_defs,
                    "{storage}{output} {method_name}({inputs}){{eprintf(\"Missing method {method_name}\\n\");abort();}}"
                )?;
                return Ok(());
            }
            MethodImpl::AliasFor(method_ref_idx) => panic!("Impossible: unrechable reached."),
        }
        let sig = def.sig();
        let stack_inputs = def.stack_inputs(asm);
        let inputs = stack_inputs
            .iter()
            .enumerate()
            .map(|(idx, (tpe, _))| {
                format!("{} {}", param_c_type(*tpe, asm), arg_param(&stack_inputs, asm, idx as u32))
            })
            .intersperse(",".into())
            .collect::<String>();
        let storage = self.storage(asm, def);
        let section = self.own_section();
        // A person who reads the C file finds a function by its symbol; the compiler needs only the short name.
        if *KEEP_C {
            writeln!(method_defs, "/* {} */", &asm[def.name()])?;
        }
        writeln!(method_defs, "{section}{storage}{output} {method_name}({inputs}){{")?;
        // An argument that came by its address is copied to bytes aligned as its type.
        for (idx, (tpe, _)) in stack_inputs.iter().enumerate() {
            if let Some(align) = asm.passed_by_address(*tpe) {
                writeln!(method_defs, "RCL_ARG_BY_ADDRESS({}, {idx}, {align})", c_tpe(*tpe, asm))?;
            }
        }
        let locals: Vec<_> = def.iter_locals(asm).copied().collect();
        for (idx, (lname, local_type)) in locals.iter().enumerate() {
            // If the name of this local is found multiple times, use the L form.

            writeln!(
                method_defs,
                "{local_type} {lname};",
                lname = local_name(&locals, asm, idx as u32),
                local_type = nonvoid_c_type(asm[*local_type], asm),
            )?;
        }
        let blocks = def.blocks(asm).unwrap().to_vec();
        // Prepare allocas, if needed.
        for root in blocks[0].roots() {
            let CILRoot::StLoc(loc, node) = asm[*root] else {
                continue;
            };
            let CILNode::LocAllocAlgined { tpe, align } = asm[node] else {
                continue;
            };
            writeln!(
                method_defs,
                "register_alloca_aligned(t{hash}, {tpe},{align});",
                hash = encode(root.as_bimap_index().get() as u64),
                tpe = c_tpe(asm[tpe], asm),
            )?;
        }
        let mut block_iter = blocks.iter().peekable();
        while let Some(block) = block_iter.next() {
            writeln!(method_defs, "bb{}:", block.block_id())?;
            let mut root_iter = block.roots().iter().peekable();
            if block.handler().is_some() {
                writeln!(method_defs, "RUST_CATCH")?;
            }
            while let Some(root_idx) = root_iter.next() {
                if let Err(err) = asm[*root_idx].clone().typecheck(sig, &locals, asm) {
                    eprintln!("Typecheck error in {}:{}", &asm[def.name()], err.describe(asm));
                    writeln!(method_defs, "fprintf(stderr,\"Attempted to execute a statement which failed to compile.\" {err:?}); abort();",err = format!("{err:?}"))?;
                    continue;
                }

                let root = self.root_to_string(
                    asm[*root_idx].clone(),
                    asm,
                    &locals[..],
                    &stack_inputs[..],
                    sig,
                    // If this is not the last block, but it is the last root of this block, check if the following block is our target. If so, use more optimized branching.
                    block_iter
                        .peek()
                        .map(|block| block.block_id())
                        .filter(|_| root_iter.peek().is_none()),
                    false,
                    block.handler().is_some(),
                );

                match root {
                    Ok(root) => {
                        if root.is_empty() {
                            continue;
                        }
                        writeln!(method_defs, "{root}")?
                    }
                    Err(err) => {
                        eprintln!("Typecheck error in {}:{}", &asm[def.name()], err.describe(asm));
                        writeln!(method_defs, "fprintf(stderr,\"Attempted to execute a statement which failed to compile.\" {err:?}); abort();",err = format!("{err:?}"))?
                    }
                }
            }
            let owner_id = block.block_id();
            if let Some(handler) = block.handler() {
                writeln!(method_defs, "}} else {{")?;
                for block in handler {
                    writeln!(method_defs, "h{owner_id}_{}:", block.block_id())?;
                    for root in block.roots() {
                        if let Err(err) = asm[*root].clone().typecheck(sig, &locals, asm) {
                            eprintln!("Typecheck error in {}:{}", &asm[def.name()], err.describe(asm));
                            writeln!(method_defs, "fprintf(stderr,\"Attempted to execute a statement which failed to compile.\" {err:?}); abort();",err = format!("{err:?}"))?;
                            continue;
                        }

                        let root = self.root_to_string(
                            asm[*root].clone(),
                            asm,
                            &locals[..],
                            &stack_inputs[..],
                            sig,
                            // If this is not the last block, but it is the last root of this block, check if the following block is our target. If so, use more optimized branching.
                            block_iter
                                .peek()
                                .map(|block| block.block_id())
                                .filter(|_| root_iter.peek().is_none()),
                            true,
                            false,
                        );

                        match root {
                            Ok(root) => {
                                if root.is_empty() {
                                    continue;
                                }
                                writeln!(method_defs, "{root}")?
                            }
                            Err(err) => {
                                eprintln!("Typecheck error in {}:{}", &asm[def.name()], err.describe(asm));
                                writeln!(method_defs, "fprintf(stderr,\"Attempted to execute a statement which failed to compile.\" {err:?}); abort();",err = format!("{err:?}"))?
                            }
                        }
                    }
                }
                writeln!(method_defs, "}}")?;
            }
        }
        writeln!(method_defs, "}}")
    }
    #[allow(clippy::too_many_arguments)]
    fn export_class(
        &mut self,
        asm: &mut super::Assembly,
        defid: ClassDefIdx,
        method_decls: &mut impl Write,
        method_defs: &mut impl Write,
        type_defs: &mut impl Write,
        defined_types: &mut FxHashSet<ClassDefIdx>,
        delayed_defs: &mut FxHashSet<ClassDefIdx>,
        extrn: bool,
    ) -> std::io::Result<()> {
        let class = asm[defid].clone();
        // Checks if this def needs to be delayed, if one of its fields is not yet defined
        if !class
            .fields()
            .iter()
            .filter_map(|(tpe, _, _)| tpe.as_class_ref())
            .chain(
                class
                    .static_fields()
                    .iter()
                    .filter_map(|fld| fld.tpe.as_class_ref()),
            )
            .filter_map(|cref| asm.class_ref_to_def(cref))
            .all(|cdef| defined_types.contains(&cdef))
        {
            delayed_defs.insert(defid);
            return Ok(());
        }
        let class_name = class_ident(&asm[class.name()]);
        // A type that knows its alignment is laid out by its own offsets alone: the C compiler adds no padding of
        // its own and aligns the type as Rust does, whether that is less (packed) or more than C would choose.
        let (layout, packed) = match class.align() {
            Some(align) => (format!("RCL_LAYOUT({align}) "), "RCL_PACKED "),
            None => (String::new(), ""),
        };
        if class.has_nonveralpping_layout() && class.explict_size().is_some() {
            writeln!(type_defs, "typedef struct {layout}{class_name}{{")?;
            let mut fields = class.fields().to_vec();
            fields.sort_by(|(_, _, a_offset), (_, _, b_offset)| {
                a_offset.unwrap().cmp(&b_offset.unwrap())
            });
            let mut last_offset = 0;
            let mut pad_count = 0;
            for (field_tpe, fname, offset) in &fields {
                let fname = escape_nonfn_name(&asm[*fname]);
                let offset = offset.unwrap();
                if offset != last_offset {
                    assert!(offset >= last_offset,"Type {class_name} has overlapping fields. offset:{offset},last_offset:{last_offset}\nfields:{fields:?}",fields = fields.iter().map(|(tpe,name,offset)| format!("{offset:?} {} {}\n",&asm[*name], tpe.mangle(asm))).collect::<String>());
                    writeln!(
                        type_defs,
                        "uint8_t pad_{pad_count}[{}];\n",
                        offset - last_offset
                    )?;
                    pad_count += 1;
                }
                last_offset = offset + asm.sizeof_type(*field_tpe);
                let field_tpe = c_tpe(*field_tpe, asm);
                writeln!(type_defs, "{field_tpe} {fname};")?;
            }
            if last_offset != class.explict_size().unwrap().get() {
                let size = class.explict_size().unwrap().get();
                if let Some((tpe, name, _)) = fields.last() {
                    //assert!(size >= last_offset, "Type {class_name} has field offset {last_offset} larger than {size}. {} {}",tpe.mangle(asm),&asm[*name]);
                    writeln!(
                        type_defs,
                        "uint8_t pad_{pad_count}[{}];\n",
                        size.checked_sub(last_offset).unwrap_or_else(||{
                            eprintln!("Type {class_name} has field offset {last_offset} larger than {size}. {} {}",tpe.mangle(asm),&asm[*name]);
                            0
                        })
                    )?;
                }
            }
            writeln!(type_defs, "}} {class_name};")?;
        } else {
            writeln!(type_defs, "typedef union {layout}{class_name}{{")?;
            for (field_tpe, fname, offset) in class.fields() {
                let fname = escape_nonfn_name(&asm[*fname]);
                let Some(offset) = offset else {
                    eprintln!(
                        "ERR: Can't export field {fname} of {class_name}, becuase it has no offset."
                    );
                    continue;
                };
                let field_tpe = c_tpe(*field_tpe, asm);
                let pad = if *offset != 0 {
                    format!("char pad[{offset}];")
                } else {
                    "".into()
                };
                writeln!(type_defs, "struct {packed}{{{pad} {field_tpe} f;}}{fname};")?;
            }
            if let Some(size) = class.explict_size() {
                writeln!(type_defs, "char force_size[{size}];", size = size.get())?;
            }
            if class.fields().is_empty() {
                writeln!(type_defs, "FORCE_NOT_ZST")?;
            }
            writeln!(type_defs, "}} {class_name};")?;
        }
        if !class.static_fields().is_empty() {
            writeln!(type_defs, "\n/*START OF STATCIDEFS*/\n")?;
        }
        for sttic in class.static_fields() {
            let StaticFieldDef {
                tpe: sfield_tpe,
                name: sfname,
                is_tls: is_thread_local,
                is_const,
                default_value,
                data,
            } = sttic;
            let fname = escape_nonfn_name(&asm[*sfname]);
            let field_tpe = nonvoid_c_type(*sfield_tpe, asm);
            let fname = class_member_name(&class_name, &fname);
            // In an assembly compiled on its own, a static is another object's, this crate's for all to name,
            // or this object's alone.
            let extrn = if !self.unit {
                if extrn { "extern" } else { "" }
            } else if asm.is_foreign_static(*sfname) {
                "extern"
            } else if asm.is_exported_static(*sfname) {
                ""
            } else {
                "static"
            };
            if let Some(data) = data.as_ref().filter(|_| extrn != "extern") {
                assert!(!*is_thread_local);
                self.export_static_data(asm, (extrn, &fname), data, type_defs)?;
                continue;
            }
            if let Some(default) = default_value {
                assert!(!*is_thread_local);

                let val = match default {
                    Const::Bool(b) => format!("{b}"),
                    Const::U64(v) => {
                        if *v < u32::MAX as u64 {
                            format!("{v}")
                        } else {
                            format!("0x{v:x}ul")
                        }
                    }
                    Const::U32(v) => {
                        format!("{v}")
                    }
                    Const::U16(v) => {
                        format!("{v}")
                    }
                    Const::U8(v) => {
                        format!("{v}")
                    }
                    _ => todo!("Unsupported default {default:?}"),
                };
                writeln!(type_defs, "{extrn} {field_tpe} {fname} = {val};")?;
                continue;
            }
            if *is_thread_local {
                writeln!(type_defs, "{extrn} _Thread_local {field_tpe} {fname};")?;
            } else {
                writeln!(type_defs, "{extrn} {field_tpe} {fname};")?;
            }
            //writeln!(type_defs, "// {sttic:?}")?;
        }
        if !class.static_fields().is_empty() {
            writeln!(type_defs, "\n/*END OF STATCIDEFS*/\n")?;
        }

        for method in class.methods() {
            let mref = &asm[method.0].clone();
            let def = asm[*method].clone();
            let is_extern = def.resolved_implementation(asm).is_extern();
            self.export_method_def(asm, &def, method_defs, method_decls)?;
            if !is_extern {
                let storage = self.storage(asm, &def);
                write!(method_decls, "{storage}")?;
                // The other objects name a function by its symbol. A function with a vector in its signature
                // has a C name that says so after the symbol, and is defined under the symbol alone.
                let symbol: &str = &asm[def.name()];
                let local = storage.starts_with("static ") || storage == "RCL_INLINE ";
                let named = self.unit && !local && mref_to_name(mref, asm) != symbol;
                Self::export_method_decl(asm, (mref, named.then_some(symbol)), method_decls)?;
            }
        }
        defined_types.insert(defid);
        Ok(())
    }
    fn export_to_write(
        &mut self,
        asm: &super::Assembly,
        out: &mut impl Write,
        lib: bool,
        extrn: bool,
    ) -> std::io::Result<()> {
        let mut asm = asm.clone();
        set_declared_externs(&asm);
        // A static of another object, or of the program this assembly is a library of, is declared by its type.
        let unit = self.unit;
        set_data_statics(&asm, |field| if unit { !asm.is_foreign_static(field.name) } else { !extrn });
        self.data_defs.clear();

        let mut method_defs = Vec::new();
        let mut method_decls = Vec::new();
        let mut type_defs = Vec::new();
        let mut defined_types: FxHashSet<ClassDefIdx> = FxHashSet::default();
        let mut delayed_defs: FxHashSet<ClassDefIdx> = asm.iter_class_def_ids().cloned().collect();
        let mut delayed_defs_copy: FxHashSet<ClassDefIdx> = FxHashSet::default();
        for (const_data, idx) in asm.const_data.1.iter() {
            let data: String = match str::from_utf8(const_data) {
                Ok(s)
                    if asm.char_is_u8()
                        && s.chars().all(|c| {
                            c.is_ascii_graphic() || matches!(c, '\0' | ' ' | '\n' | '\t' | '\r')
                        }) =>
                {
                    // Rust writes a zero byte as `\0`, which C reads together with the digits after it.
                    byte_literal(const_data)
                }
                Ok(_) | Err(_) => const_data
                    .iter()
                    .map(|u| format!("{u}"))
                    .intersperse(",".into())
                    .collect(),
            };
            let encoded = encode(idx.inner() as u64);

            let storage = if self.unit { "static " } else { "" };
            // The alignment constants are read with (`const_buffer_align`), whatever the compiler gives an array.
            let align = 1_u64 << const_data.len().trailing_zeros().min(4);
            let aligned = if const_data.is_empty() || align == 1 {
                String::new()
            } else {
                // tcc heeds `_Alignas` here, and no `aligned` attribute after the name.
                format!("_Alignas({align}) ")
            };
            writeln!(type_defs, "{storage}uint8_t {aligned}c_{encoded}[] = {{{data}}};")?;
        }
        // Ensure RustVoid present
        let rust_void = asm.rust_void();
        self.export_class(
            &mut asm,
            rust_void,
            &mut method_decls,
            &mut method_defs,
            &mut type_defs,
            &mut defined_types,
            &mut delayed_defs,
            extrn,
        )?;
        delayed_defs.remove(&rust_void);
        while !delayed_defs.is_empty() {
            std::mem::swap(&mut delayed_defs, &mut delayed_defs_copy);
            for class_def in &delayed_defs_copy {
                self.export_class(
                    &mut asm,
                    *class_def,
                    &mut method_decls,
                    &mut method_defs,
                    &mut type_defs,
                    &mut defined_types,
                    &mut delayed_defs,
                    extrn,
                )?;
            }
            delayed_defs_copy.clear();
        }
        let mut header: String = include_str!("c_header.h").into();
        if !asm.has_tcctor() && !self.unit {
            header = header.replace("void _tcctor();", "");
            header = header.replace("_tcctor();", "");
        }

        out.write_all(include_str!("c_int128.h").as_bytes())?;
        out.write_all(header.as_bytes())?;
        out.write_all(b"\n/*END OF BUILTIN HEADER*/\n")?;
        out.write_all(&type_defs)?;
        out.write_all(b"\n/*END OF TYPEDEFS*/\n")?;
        out.write_all(&method_decls)?;
        out.write_all(b"\n/*END OF METHODECLS*/\n")?;
        out.write_all(&self.data_defs)?;
        out.write_all(&method_defs)?;
        if self.unit {
            // What this object has to run before the program does: `main` runs it for every object.
            let run = |present: bool, name: &str| if present { escape_ident(name) } else { "0".into() };
            writeln!(
                out,
                "static rcl_unit rcl_this_unit = {{{statics}, {thread}, {init}, 0}};\n__attribute((constructor)) static void rcl_register_this_unit(void) {{ rcl_register(&rcl_this_unit); }}",
                statics = run(asm.has_cctor(), super::asm::CCTOR),
                thread = run(asm.has_tcctor(), super::asm::TCCTOR),
                init = run(asm.has_user_init(), super::asm::USER_INIT),
            )?;
            for (index, forwarder) in asm.forwarders().iter().enumerate() {
                let words = |named: bool| {
                    (0..forwarder.words)
                        .map(|word| if named { format!("uintptr_t a{word}") } else { format!("a{word}") })
                        .intersperse(",".into())
                        .collect::<String>()
                };
                let (params, args) = (words(true), words(false));
                let params = if params.is_empty() { "void" } else { &params };
                let output = if forwarder.returns { "uintptr_t" } else { "void" };
                let symbol = &forwarder.symbol;
                writeln!(out, "{output} rcl_forward_{index}({params}) __asm__(\"{symbol}\");")?;
                let body = match &forwarder.target {
                    Some(target) => {
                        writeln!(out, "{output} rcl_forwarded_{index}({params}) __asm__(\"{target}\");")?;
                        let ret = if forwarder.returns { "return " } else { "" };
                        format!("{ret}rcl_forwarded_{index}({args});")
                    }
                    None => String::new(),
                };
                writeln!(out, "{output} rcl_forward_{index}({params}) {{ {body} }}")?;
            }
            if !lib {
                writeln!(out, "int main(int argc_input, char **argv_input) {{ argc = argc_input; argv = argv_input; rcl_start(); entrypoint(); return 0; }}")?;
            }
        } else if !lib {
            call_entry(out, &asm)?;
        }
        Ok(())
    }

    fn set_sfi(
        &mut self,
        line_start: u32,
        file: super::bimap::Interned<IString>,
        asm: &Assembly,
    ) -> String {
        if file == self.curr_fname {
            format!("#line {line_start} ")
        } else {
            self.curr_fname = file;
            format!("#line {line_start} {file:?}", file = &asm[file])
        }
    }
}
/// The element type of the array whose `set_Item` function `method` is, when the element is passed by value: the
/// class of an array of a set length is its first element, with the size of them all.
fn array_set_element(asm: &Assembly, method: &MethodRef, params: &[Type]) -> Option<Type> {
    if method.kind() != MethodKind::Instance || &asm[method.name()] != "set_Item" || params.len() != 3 {
        return None;
    }
    let def = asm.class_ref_to_def(method.class())?;
    let element = match asm[def].fields() {
        [(element, name, Some(0))] if &asm[*name] == "f0" => *element,
        _ => return None,
    };
    let by_value = element == params[2]
        && !matches!(element, Type::Void | Type::SIMDVector(_))
        && asm.passed_by_address(element).is_none();
    by_value.then_some(element)
}
/// The field `name` of a value of the class `owner`, as C names it: a class that says where each of its fields
/// lies holds each in a union of its own.
fn member(asm: &Assembly, owner: Interned<ClassRef>, name: &str) -> String {
    let name = escape_nonfn_name(name);
    let plain = asm
        .class_ref_to_def(owner)
        .is_some_and(|def| asm[def].has_nonveralpping_layout());
    if plain { name } else { format!("{name}.f") }
}
/// The type of a structure a store copies from memory to memory that may be the same memory in part, if the
/// store of `value` to `addr` is one. Two places a function names apart never are: only the fields of one enum,
/// union or coroutine overlap, and the compiler lays two of them over each other when the value of one moves to
/// the other through a temporary, which the optimiser here then drops. C does not define such an assignment
/// (`rep movs` copies the first bytes over the rest), so its value goes through a copy of its own.
fn overlapping_copy(asm: &Assembly, addr: Interned<CILNode>, value: Interned<CILNode>) -> Option<Type> {
    // The local or argument whose own memory an address is in; `None` behind a pointer.
    fn held_in(asm: &Assembly, mut node: Interned<CILNode>) -> Option<(bool, u32)> {
        loop {
            match &asm[node] {
                CILNode::LdLocA(local) => return Some((true, *local)),
                CILNode::LdArgA(arg) => return Some((false, *arg)),
                CILNode::LdFieldAddress { addr, .. }
                | CILNode::RefToPtr(addr)
                | CILNode::PtrCast(addr, _) => node = *addr,
                _ => return None,
            }
        }
    }
    let (source, tpe) = match &asm[value] {
        CILNode::LdInd { addr, tpe, .. } => (*addr, asm[*tpe]),
        CILNode::LdField { addr, field } => (*addr, asm[*field].tpe()),
        _ => return None,
    };
    if !matches!(tpe, Type::ClassRef(_)) {
        return None;
    }
    match (held_in(asm, addr), held_in(asm, source)) {
        (Some(to), Some(from)) if to != from => None,
        (Some(_), None) | (None, Some(_)) => None,
        _ => Some(tpe),
    }
}
/// The start of the names of the `c_int128.h` macros for this 128-bit integer.
fn wide_prefix(int: Int) -> &'static str {
    match int {
        Int::U128 => "RCL_U128",
        Int::I128 => "RCL_I128",
        _ => panic!("{int:?} is not 128 bits wide"),
    }
}
/// The 128-bit integer an operation on these two types is done in, if either is one. As in C, one unsigned
/// operand makes the operation unsigned.
fn wide_kind(lhs: Type, rhs: Type) -> Option<Int> {
    match (lhs, rhs) {
        (Type::Int(Int::U128), _) | (_, Type::Int(Int::U128)) => Some(Int::U128),
        (Type::Int(Int::I128), _) | (_, Type::Int(Int::I128)) => Some(Int::I128),
        _ => None,
    }
}
/// A 128-bit constant.
fn wide_const(value: u128, int: Int) -> String {
    format!(
        "{}_C(0x{:x}uLL, 0x{:x}uLL)",
        wide_prefix(int),
        (value >> 64) as u64,
        value as u64
    )
}
/// `value`, of type `from`, as the 128-bit integer `to`: what a C cast to `to` gives.
fn widen(value: &str, from: Type, to: Int) -> String {
    let prefix = wide_prefix(to);
    match from {
        Type::Int(int @ (Int::I128 | Int::U128)) if int == to => value.into(),
        Type::Int(Int::I128) => format!("RCL_128_AS_U({value})"),
        Type::Int(Int::U128) => format!("RCL_128_AS_I({value})"),
        Type::Int(int) if int.is_signed() => format!("{prefix}_FROM_I64({value})"),
        Type::Int(_) | Type::Bool => format!("{prefix}_FROM_U64({value})"),
        Type::Ptr(_) | Type::Ref(_) | Type::FnPtr(_) => {
            format!("{prefix}_FROM_U64((uintptr_t)({value}))")
        }
        Type::Float(_) => format!("{prefix}_FROM_F64({value})"),
        _ => panic!("{from:?} can't be made a 128-bit integer"),
    }
}
/// `value`, of type `from`, as the 128-bit integer `to`, with the new high bits copied from its sign bit when
/// `signed` and zero otherwise, whatever the signedness of `from`.
fn extend_to_wide(value: &str, from: Type, to: Int, signed: bool) -> String {
    let prefix = wide_prefix(to);
    match from {
        Type::Int(Int::I128 | Int::U128) => widen(value, from, to),
        Type::Int(int) => {
            let bits = int.bits().unwrap_or(64);
            if signed {
                format!("{prefix}_FROM_I64((int{bits}_t)({value}))")
            } else {
                format!("{prefix}_FROM_U64((uint{bits}_t)({value}))")
            }
        }
        _ => widen(value, from, to),
    }
}
/// A binary operation with a 128-bit left side, as the `c_int128.h` macro for it.
fn wide_binop(lhs: &str, lhs_tpe: Type, rhs: &str, rhs_tpe: Type, op: BinOp) -> String {
    if let BinOp::Shl | BinOp::Shr | BinOp::ShrUn = op {
        // A shift is done in the type of the value shifted; the amount is an ordinary integer.
        let Type::Int(int) = lhs_tpe else {
            panic!("{lhs_tpe:?} can't be shifted as a 128-bit integer")
        };
        let prefix = wide_prefix(int);
        let amount = match rhs_tpe {
            Type::Int(Int::I128 | Int::U128) => format!("RCL_128_LO64({rhs})"),
            _ => rhs.into(),
        };
        return match op {
            BinOp::Shl => format!("{prefix}_SHL({lhs}, {amount})"),
            _ => format!("{prefix}_SHR({lhs}, {amount})"),
        };
    }
    let wide = wide_kind(lhs_tpe, rhs_tpe).expect("one side of a 128-bit operation is 128 bits wide");
    let prefix = wide_prefix(wide);
    let lhs = widen(lhs, lhs_tpe, wide);
    let rhs = widen(rhs, rhs_tpe, wide);
    let name = match op {
        BinOp::Add => "ADD",
        BinOp::Sub => "SUB",
        BinOp::Mul => "MUL",
        BinOp::Div | BinOp::DivUn => "DIV",
        BinOp::Rem | BinOp::RemUn => "REM",
        BinOp::And => "AND",
        BinOp::Or => "OR",
        BinOp::XOr => "XOR",
        BinOp::Eq => "EQ",
        BinOp::Lt | BinOp::LtUn => "LT",
        BinOp::Gt | BinOp::GtUn => "GT",
        BinOp::Shl | BinOp::Shr | BinOp::ShrUn => unreachable!("shifts are written above"),
    };
    format!("{prefix}_{name}({lhs}, {rhs})")
}
fn call_entry(out: &mut impl Write, asm: &Assembly) -> Result<(), std::io::Error> {
    let cctor_call = if asm.has_cctor() { "_cctor();" } else { "" };

    writeln!(out,"int main(int argc_input, char** argv_input){{\n#ifndef __SDCC\nargc = argc_input;if(argc < 1)abort();\nargv = argv_input;if(argv == (char**)0)abort();\n#endif\n{cctor_call}entrypoint();\nreturn 0;}}")?;
    Ok(())
}
impl CExporter {
    /// Exports `asm`, one codegen unit named `name`, to the C file `c_path` and compiles that to `object`.
    /// The unit that holds `main` holds the part of the runtime a program has once.
    pub fn export_unit(
        asm: &Assembly,
        name: &str,
        c_path: &Path,
        object: &Path,
        debug: bool,
    ) -> std::io::Result<()> {
        let is_main = asm.has_entrypoint();
        let mut exporter = Self::new(!is_main, vec![], vec![]);
        exporter.unit = true;
        exporter.source_lines = debug;
        // An object file numbers its sections in 16 bits, and tcc writes no object with more: each section with
        // an address in it has a second one for its relocations. The definitions of a very large unit share
        // sections, a few to each.
        let definitions = asm.method_defs().len()
            + (asm.class_defs().values()).map(|class| class.static_fields().len()).sum::<usize>();
        exporter.section_shared_by = u32::try_from(definitions / 20_000 + 1).unwrap();
        let phase = std::time::Instant::now();
        let mut c_out = std::io::BufWriter::new(std::fs::File::create(c_path)?);
        exporter.export_to_write(asm, &mut c_out, !is_main, false)?;
        c_out.flush()?;
        drop(c_out);
        crate::utilis::record_timing(&format!("{name}/write_c"), phase);
        let phase = std::time::Instant::now();
        let mut cmd = std::process::Command::new(Self::c_compiler());
        cmd.arg("-DRCL_UNIT");
        if is_main {
            cmd.arg("-DMAIN_FILE");
        }
        cmd.args(["-fPIC", "-c"]).arg(c_path).arg("-o").arg(object);
        if debug {
            cmd.arg("-g");
        }
        cmd.arg("-Werror=implicit-function-declaration");
        if Self::is_tcc() {
            // tcc writes its unwind tables as if every function were in one section, and a linker other than
            // mold refuses them. Nothing reads them: a panic unwinds by the code this backend emits.
            cmd.args(["-std=c11", "-pthread", "-fno-asynchronous-unwind-tables"]);
            if Self::native_tls() {
                cmd.arg("-DRCL_NATIVE_TLS");
            }
        } else {
            cmd.args(["-Wno-address-of-packed-member", "-Wno-unused-function"]);
            cmd.args(RUST_RULES);
            // A section for each function and each datum: a program links only the ones it uses.
            cmd.args(["-ffunction-sections", "-fdata-sections"]);
            // The first level: the second took half again as long on the crates measured, and their tests ran
            // no faster for it.
            cmd.arg(if *NO_OPT { "-O0" } else { "-O1" });
        }
        // What the build asks of the C compiler comes last, and so over what is asked here.
        cmd.args(env_c_args());
        let mut out = cmd.output()?;
        if out.status.success() && !exporter.beside.is_empty() {
            out = Self::add_beside(&exporter.beside, c_path, object)?;
        }
        crate::utilis::record_timing(&format!("{name}/compile_c"), phase);
        if out.status.success() {
            // The C of a program is several times the size of its objects, and only a failure is read from it.
            if !*KEEP_C {
                std::fs::remove_file(c_path)?;
            }
            return Ok(());
        }
        Err(std::io::Error::other(format!(
            "the C compiler failed: {cmd:?}\n{}",
            String::from_utf8_lossy(&out.stderr)
        )))
    }
    /// Compiles the functions of `beside` with the optimising compiler and makes their object one with `object`,
    /// the unit's own. Gives the output of the step that failed, or of the last.
    fn add_beside(beside: &[u8], c_path: &Path, object: &Path) -> std::io::Result<std::process::Output> {
        let (source, own) = (c_path.with_extension("beside.c"), object.with_extension("own.o"));
        let compiled = object.with_extension("beside.o");
        let mut text = b"#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n".to_vec();
        text.extend(beside);
        std::fs::write(&source, text)?;
        let compiler = Self::compiler_of_assembly().unwrap_or_else(Self::c_compiler);
        let mut out = std::process::Command::new(compiler)
            .args(["-fPIC", "-O1", "-ffunction-sections", "-c"])
            .arg(&source)
            .arg("-o")
            .arg(&compiled)
            .output()?;
        if out.status.success() {
            std::fs::rename(object, &own)?;
            out = std::process::Command::new("ld").arg("-r").args([&own, &compiled]).arg("-o").arg(object).output()?;
        }
        if out.status.success() {
            for file in [&source, &own, &compiled] {
                std::fs::remove_file(file)?;
            }
        }
        Ok(out)
    }
    /// tcc's runtime library, from the directory tcc says it is installed in.
    fn tcc_runtime() -> Option<std::path::PathBuf> {
        let dirs = std::process::Command::new(Self::c_compiler())
            .arg("-print-search-dirs")
            .output()
            .ok()?;
        let dirs = String::from_utf8_lossy(&dirs.stdout);
        let install = dirs.lines().find_map(|line| line.strip_prefix("install: "))?;
        Some(Path::new(install.trim()).join("libtcc1.a"))
    }
    fn export_to_file(
        &mut self,
        c_path: &Path,
        asm: &Assembly,
        target: &Path,
        lib: bool,
        extrn: bool,
        is_main: bool,
    ) -> Result<(), std::io::Error> {
        let mut c_out = std::io::BufWriter::new(std::fs::File::create(c_path)?);
        println!("Exporting {c_path:?}");

        let phase = std::time::Instant::now();
        self.export_to_write(asm, &mut c_out, lib, extrn)?;
        crate::utilis::record_timing("write_c", phase);
        println!("Exported {c_path:?}");
        // Needed to ensure the IL file is valid!
        c_out.flush().unwrap();
        drop(c_out);

        let mut cmd = std::process::Command::new(Self::c_compiler());
        if is_main {
            cmd.args(["-DMAIN_FILE"]);
        }
        cmd.args(env_c_args());
        cmd.arg("-fPIC");
        // tcc compiles and a C compiler driver links: tcc's own linker knows neither weak references nor the
        // unwinder's library, and its objects are not for every linker (mold takes them).
        let tcc_object = (Self::is_tcc() && !lib).then(|| {
            let mut object = target.as_os_str().to_owned();
            object.push(".o");
            std::path::PathBuf::from(object)
        });
        cmd.arg(c_path)
            .arg("-o")
            .arg(tcc_object.as_deref().unwrap_or(target));
        if !*NO_DEBUG {
            cmd.arg("-g");
        }
        // A function called with no declaration in sight returns `int` in C: a pointer it returns loses its upper
        // half, which shows only once the heap lies above 4 GiB (a thread's own arena does).
        cmd.arg("-Werror=implicit-function-declaration");
        if !Self::is_tcc() {
            // Every type is packed and carries its own alignment, so each pointer into one would be reported.
            cmd.arg("-Wno-address-of-packed-member");
        }
        if Self::is_tcc() {
            // tcc has no sanitizers and no optimisation levels; it needs to be told its thread-locals are real.
            // Its default is C99, where the C library does not declare `aligned_alloc`.
            cmd.arg("-std=c11");
            cmd.arg("-pthread");
            if Self::native_tls() {
                cmd.arg("-DRCL_NATIVE_TLS");
            }
        } else if *UB_CHECKS && *PARTS == 1 {
            cmd.args([
                "-fsanitize=undefined,alignment",
                "-fno-sanitize=leak",
                "-fno-sanitize-recover",
                "-O0",
            ]);
        } else if !*NO_OPT {
            cmd.args(RUST_RULES);
            cmd.arg("-O2");
        } else {
            cmd.arg("-O0");
        };
        if lib || tcc_object.is_some() {
            cmd.arg("-c");
        } else {
            cmd.arg("-lm");
            cmd.args(&self.dirs);
            cmd.args(&self.libs);
        }
        if *ANSI_C {
            cmd.arg("-std=c89");
        }
        println!("Compiling {c_path:?} with {cmd:?}");
        let phase = std::time::Instant::now();
        let mut out = cmd.output().unwrap();
        crate::utilis::record_timing("compile_c", phase);
        println!("Compiled {c_path:?}");
        if let Some(object) = tcc_object.as_deref().filter(|_| out.status.success()) {
            let phase = std::time::Instant::now();
            cmd = std::process::Command::new(
                std::env::var("RCL_LINK_CC").unwrap_or_else(|_| "cc".to_owned()),
            );
            cmd.arg("-fuse-ld=mold").arg(object).arg("-o").arg(target);
            cmd.args(["-pthread", "-lm"]);
            // The functions tcc's code calls for what other compilers do inline.
            cmd.args(Self::tcc_runtime());
            cmd.args(&self.dirs);
            cmd.args(&self.libs);
            println!("Linking {object:?} with {cmd:?}");
            out = cmd.output().unwrap();
            crate::utilis::record_timing("link_c", phase);
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        if !*LINKER_RECOVER {
            // The compiler's exit status tells whether it failed: its warnings quote Rust source, which holds any
            // word.
            assert!(
                out.status.success(),
                "stdout:{} stderr:{} cmd:{cmd:?}",
                stdout,
                String::from_utf8_lossy(&out.stderr)
            );
            println!(
                "linker success. stdout:{} stderr:{} cmd:{cmd:?}",
                stdout,
                String::from_utf8_lossy(&out.stderr)
            );
        }

        Ok(())
    }
}

/// What an optimising C compiler has to be told, because C leaves it undefined and Rust defines it: memory is
/// read through a pointer of any type, integers wrap, and so do pointers (`wrapping_add` may leave its object,
/// pass zero and come back), so that a pointer made by arithmetic is not known to be one that is never null.
/// (`-Ofast` would add what Rust forbids: floats that are assumed never to be NaN or infinite.)
const RUST_RULES: [&str; 4] = [
    "-fno-strict-aliasing",
    "-fwrapv",
    "-fwrapv-pointer",
    "-fno-delete-null-pointer-checks",
];
fn env_c_args() -> Vec<String> {
    let Ok(var) = std::env::var("CFLAGS") else {
        return vec![];
    };
    var.split_ascii_whitespace()
        .map(|s| s.to_string())
        .collect()
}
impl Exporter for CExporter {
    type Error = std::io::Error;

    fn export(
        &mut self,
        asm: &super::Assembly,
        target: &std::path::Path,
    ) -> Result<(), Self::Error> {
        if *PARTS == 1 {
            // The IL file should be next to the target
            let c_path = target.with_extension("c");
            self.export_to_file(&c_path, asm, target, self.is_lib, false, true)
        } else {
            let mut parts = vec![];
            for (id, part) in asm.split_to_parts(*PARTS).enumerate() {
                let name = target.file_stem().unwrap().to_string_lossy().into_owned();
                let target = target
                    .with_file_name(format!("{name}_{id}"))
                    .with_extension("o");
                let c_path = target.with_extension("c");
                self.export_to_file(&c_path, &part, &target, true, true, id == 0)?;
                parts.push(target);
            }

            let mut cmd = std::process::Command::new(Self::c_compiler());
            cmd.args(env_c_args());
            cmd.args(&self.dirs);

            cmd.args(&self.libs);
            cmd.args(parts);
            cmd.arg("-o").arg(target).arg("-g").arg("-lm");

            let c_path = target.with_extension("c");
            let only_statics = asm.only_statics();

            self.export_to_file(&c_path, &only_statics, target, true, false, false)?;
            let mut option = std::fs::OpenOptions::new();
            option.read(true);
            option.append(true);
            if !self.is_lib {
                let mut c_file = option.open(&c_path).unwrap();
                call_entry(&mut c_file, asm).unwrap();
            } else if target
                .extension()
                .is_some_and(|s| s.as_encoded_bytes() == b"so")
            {
                cmd.arg("-shared");
            } else {
                cmd.arg("-c");
            }
            cmd.arg(c_path);

            println!("Linking {target:?}");
            let out = cmd.output().unwrap();
            println!("Linked {target:?}");
            let stdout = String::from_utf8_lossy(&out.stdout);
            if !*LINKER_RECOVER {
                assert!(
                    out.status.success(),
                    "stdout:{} stderr:{} cmd:{cmd:?}",
                    stdout,
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            if let Some(rustc) = asm.get_section(".rustc") {
                // .rustc section data
                let meta_path = target.with_extension("meta");
                // Write section data.
                std::fs::File::create(&meta_path)
                    .unwrap()
                    .write_all(rustc)
                    .unwrap();
                let copy = std::process::Command::new("objcopy")
                    .arg(target)
                    .arg("--add-section")
                    .arg(format!(
                        ".rustc={meta_path}",
                        meta_path = meta_path.to_str().unwrap()
                    ))
                    .output()
                    .unwrap();
                assert!(copy.status.success());
            }
            Ok(())
        }
    }
}

#[must_use]
pub fn class_to_mangled(class: &super::ClassRef, asm: &Assembly) -> String {
    let assembly = match class.asm() {
        Some(asm_idx) => &asm[asm_idx],
        None => "",
    };
    format!("{assembly}{name}", name = escape_ident(&asm[class.name()]))
}
#[must_use]
pub fn name_sig_class_to_mangled(
    name: &str,
    sig: super::Interned<FnSig>,
    class: Option<Interned<ClassRef>>,
    asm: &Assembly,
) -> String {
    let class = match class {
        Some(_) => todo!(),
        None => todo!(),
    };
}
