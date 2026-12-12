#![feature(rustc_private)]
#![feature(let_chains)]
#![feature(f16, alloc_error_hook)]
#![warn(clippy::pedantic)]
// Used for handling some configs. Will be refactored later.
#![allow(clippy::assertions_on_constants)]
// The complexity is managable for now.
#![allow(clippy::too_many_lines)]
// Not a big issue.
#![allow(clippy::module_name_repetitions)]
// docs are WIP
#![allow(
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::module_inception
)]
//#![warn(missing_docs)]
//#![warn(clippy::missing_docs_in_private_items)]

//#![deny(dead_code)]

//! Rustc Codegen CLR - an experimental rustc backend compiling Rust for .NET. This project aims to bring the speed and memory efficency of Rust to .NET.
//!
//! # Explaing the project
//!  
//! This part of the documentation aims to help anyone interested in the project better understand the guiding principles behind it, and its architecture.
//! It is a bit more on the techincal side, but please feel free to ask me if anything is unclear.
//!
//! ## Guiding principles
//!
//! The project aims to keep it's codebase as simple as possible, at the cost of increased compile times. Compile times still should be on par with someting like
//! LLVM, due to the project not needing to perform as many complex optimzations.
//!
//! ### Functional
//!
//! The project heavily uses functional programing style. Each element of Rust MIR is handled by a simple pure function, which takes the MIR element,
//! and returns a single translated item, eg. a method, a list of CIL ops, or type definitions. All parameters passed to the functuion are immutable:
//! this heavily simplifies testing, and makes the backend far more predictable. It also makes recovering from errors very easy, since we don't have to deal
//! with potential changes to mutable structutes.
//! This does have its drawbacks(it makes allocating additional local variables harder than it needs to be), but its benefits outhgweight the issues it brings,
//! at least at this point in time.
//!
//! One notable exeception to this rule is the [`crate::type::tycache::TyCache`] - a structure used for caching type translations. Since it needs to perform some expensive work(eg. find `core::ptr::metadata::PtrComponents`)
//! upfront, reusing the `TyCache` for a whole codegen unit is needed. Thus, it is passed by a mutable reference. `TyCache` can be easily reset after a panic, ensuirng panic recovery is safe.
//!
//! ## Faithful to MIR
//!
//! The project first translates MIR to CIL in a very precise, but inefficient fasion. This is a deliberate choice - it recduces the chance of bugs, and enables easy checking of the resulting CIL.
//!
//! Since any given  MIR statement will always result in the same ops, and the ops from each statement are kept separate, any misformed piece of CIL byecode can be easily traced back to a
//! particular MIR statement.
//!
//! This way, it is far less likely that a piece of code will be miscompiled. It also helps with debuging, and allows us to achieve a very high-level translation of MIR.
//!
//! This intermediate, inefficent CIL can be optimized using the functions within the [`crate::opt`] module. Those optimzations are allowed to do things like reorder statements, remove/add locals, etc.
//! So, when debuging issues, it is recomeded the additional optimzations be turned off by seting the enviroment varaible `OPTIMIZE_CIL` to 0.
//!
//! ## Internal IR
//!
//! The project-internal IR(CIL trees) is defined in the module [`crate::cil_tree`]. Additional CIL-related data structures, such as call targets and field descriptors can be found in [`crate::cil`].
//! [`crate::cil_tree`] will also contain a brief overview of the CIL represenation used by the project.
//!
//! ## Type represenation
//!
//! All type-related data structures are defined in the module [`crate::type`]
//!
//! ## MIR handling
//!
//! Each MIR element is handled by a function defined in a module with the corresponding name. For example, MIR statements are handled by the function [`crate::statement::handle_statement`].
//!
//! # Where the compilation starts
//!
//! Almost everyting in this file is related to things specific to the rust compiler - reciving MIR from rustc, loading/saving intermediate data,
//! linking the final executable.
//! The compilation process really begins in [`crate::assembly::add_item`] - this is where an item - static, function, or inline assembly - gets turned into
//! its .NET representation. The [`crate::assembly::add_fn`] uses [`cilly::asm::Assembly::add_typedef`] to add all types needed by a method to the
//! assembly. `add_fn` gets the function name, signature, local varaiables and MIR. It uses `handle_statement` and `handle_terminator` turn MIR statements
//! and block terminators into CIL ops.
// TODO: Extend project desctiption.

// References to internal rustc crates.
extern crate rustc_abi;
extern crate rustc_ast;

extern crate rustc_codegen_ssa;
extern crate rustc_const_eval;
extern crate rustc_data_structures;
extern crate rustc_driver;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_index;
extern crate rustc_metadata;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;
extern crate rustc_symbol_mangling;
extern crate rustc_target;
extern crate rustc_ty_utils;
pub use rustc_codegen_clr_place::*;
// Modules
/// Code handling the creation of aggreate values (Arrays, enums,structs,tuples,etc.)
mod aggregate;
/// Representation of a .NET assembly
pub mod assembly;
/// Moudle containing defintion of basic blocks and method operating on them.
pub mod basic_block;
/// Code handling binary operations
mod binop;
mod call_info;
/// Where a call was made from, for `#[track_caller]`.
mod caller_location;
/// Code hansling rust `as` casts.
mod casts;
/// Runtime errors and utlity functions/macros related to them
mod codegen_error;
/// Test harnesses.
pub mod compile_test;
/// Implementation of compiletime features neccessary for interop.
mod comptime;
/// Locals that hold one constant, read where the constant lies.
mod const_locals;
mod moved_locals;
/// Method compilation context
mod fn_ctx;
/// Signature of a function (inputs)->output
pub mod function_sig;
/// Interop type handling.
mod interop;
pub mod native_pastrough;
/// Handles a MIR operand.
mod operand;
/// Converts righthandside of a MIR statement into CIL ops.
mod rvalue;
/// Code dealing with truning an individual MIR statement into CIL ops.
pub mod statement;
/// Converts a terminator of a basic block into CIL ops.
mod terminator;
/// Code related to types.
pub mod r#type;

/// Implementations of unary operations.
mod unop;
/// Contains small helper functions(debug assertions, functions used to get field names, etc), which are frequently used, but are not specific to a part of the coodegen.
mod utilis;

pub mod config;
mod unsize;
/// Unwinding in C: a panic returns through its callers.
mod unwind;
/// One object for each codegen unit, through the compiler's own driver.
mod units;
// rustc functions used here.
use cilly::{
    Assembly,
    {cilnode::MethodKind, MethodRef},
};
use rustc_codegen_clr_ctx::MethodCompileCtx;
use rustc_codegen_ssa::{
    back::archive::{ArArchiveBuilder, ArchiveBuilder, ArchiveBuilderBuilder},
    traits::CodegenBackend,
    CompiledModule, CompiledModules, CrateInfo, ModuleKind,
};

use rustc_metadata::EncodedMetadata;
use rustc_middle::{dep_graph::WorkProductMap, ty::TyCtxt};
use rustc_session::{
    config::{OutputFilenames, OutputType},
    EarlySession, IncrCompSession, Session,
};
use rustc_target::spec::{Arch, Os};

use std::{any::Any, path::Path};
/// Immutable string - used to save a bit of memory on storage.
pub type IString = cilly::IString;
/// Immutable string - used to save a bit of memory on storage.
pub type AString = std::sync::Arc<Box<str>>;

/// An instance of the codegen.
struct MyBackend;
impl CodegenBackend for MyBackend {
    fn name(&self) -> &'static str {
        "clr"
    }
    fn target_cpu(&self, sess: &Session) -> String {
        sess.target.cpu.to_string()
    }
    /// rustc checks each function it instantiates: one that takes or returns a vector by value has to have the
    /// target feature whose registers hold the vector. This backend passes a vector as it passes a struct, in
    /// no vector register, and names no vector feature (`target_config`), so the check has nothing to guard.
    fn provide(&self, providers: &mut rustc_middle::util::Providers) {
        providers.queries.check_mono_item = |_, _| {};
    }
    /// Lowers a crate. A program whose crates are each compiled to objects goes through the compiler's own
    /// driver, one codegen unit at a time (`units`); any other becomes one assembly, held in memory.
    fn codegen_crate<'a>(&self, tcx: TyCtxt<'_>) -> Box<dyn Any> {
        cilly::c_exporter::CExporter::choose_c_compiler(!matches!(
            tcx.sess.opts.optimize,
            rustc_session::config::OptLevel::No | rustc_session::config::OptLevel::Less
        ));
        if *config::C_OBJECTS {
            return Box::new(rustc_codegen_ssa::base::codegen_crate(units::Units::default(), tcx));
        }
        let phase = std::time::Instant::now();
        let cgus = tcx.collect_and_partition_mono_items(());
        let krate = tcx.crate_name(rustc_span::def_id::LOCAL_CRATE);
        cilly::utilis::record_timing(&format!("{krate}/collect"), phase);
        let phase = std::time::Instant::now();

        let mut asm = Assembly::default();
        asm.set_crate_salt(tcx.stable_crate_id(rustc_span::def_id::LOCAL_CRATE).as_u64());
        let _ = cilly::utilis::get_environ(&mut asm);
        // An item every codegen unit has its own copy of is compiled once.
        let mut added = rustc_data_structures::fx::FxHashSet::default();
        for cgu in cgus.codegen_units {
            for (item, _) in cgu.items() {
                if !added.insert(*item) || assembly::is_c_runtime_function(*item, tcx) {
                    continue;
                }
                assembly::add_item(&mut asm, *item, tcx).expect("Could not add function");
            }
        }
        units::add_entry(&mut asm, tcx);
        cilly::utilis::record_timing(&format!("{krate}/lower"), phase);
        Box::new(asm)
    }

    /// The compiler's driver is given no part of a crate to optimise across its units: each is a C file.
    fn init(&mut self, _: &EarlySession) -> rustc_session::CodegenBackendInit {
        rustc_session::CodegenBackendInit {
            thin_lto_supported: false,
            ..Default::default()
        }
    }

    fn target_config(&self, sess: &EarlySession) -> rustc_codegen_ssa::TargetConfig {
        // No vector feature is in the base set, so a crate that asks takes its plain code: that is what a C compiler
        // makes fast, and vector intrinsics are run one element at a time here. A crate that cannot build without
        // one is given it by `-Ctarget-feature`, or by name in `CRATE_TARGET_FEATURES`.
        let base: &[&str] = match sess.target.arch {
            Arch::X86_64 if sess.target.os != Os::None => &["fxsr", "x87"],
            Arch::AArch64 => match &sess.target.os {
                Os::None => &[],
                // On macOS the aes, sha2 and sha3 features are enabled by default and ring
                // fails to compile on macOS when they are not present.
                Os::MacOs => &["neon", "aes", "sha2", "sha3"],
                // AArch64 mandates Neon support
                _ => &["neon"],
            },
            _ => &[],
        };
        // `CRATE_TARGET_FEATURES=ring=sse,sse2;other=avx` gives crates features by name: the build that sets it
        // need not pass flags of its own to some crates, which cargo takes from a file and not from the environment.
        let named = std::env::var("CRATE_TARGET_FEATURES").unwrap_or_default();
        let of_crate: Vec<&str> = named
            .split(';')
            .filter_map(|entry| entry.split_once('='))
            .filter(|(name, _)| sess.opts.crate_name.as_deref() == Some(name.trim()))
            .flat_map(|(_, features)| features.split(','))
            .map(str::trim)
            .collect();
        // The C compiler has no feature names of its own to tell the user about.
        let target_features = rustc_codegen_ssa::target_features::internal_target_features::<0>(
            sess,
            |_| Default::default(),
            |feature| base.contains(&feature) || of_crate.contains(&feature),
        );
        rustc_codegen_ssa::TargetConfig {
            internal_target_features: target_features,
            has_reliable_f16: false,
            has_reliable_f16_math: false,
            has_reliable_f16b: false,
            has_reliable_f128: false,
            has_reliable_f128_math: false,
        }
    }
    /// Ends the lowering of a crate: waits for the objects of its codegen units, or saves the one assembly of
    /// a crate that is linked as a whole to a .bc file.
    fn join_codegen(
        &self,
        ongoing_codegen: Box<dyn Any>,
        sess: &Session,
        incr_comp_session: Option<&IncrCompSession>,
        outputs: &OutputFilenames,
        crate_info: &CrateInfo,
    ) -> (CompiledModules, WorkProductMap) {
        use std::io::Write;
        let ongoing_codegen = match ongoing_codegen
            .downcast::<rustc_codegen_ssa::back::write::OngoingCodegen<units::Units>>()
        {
            Ok(units) => return units.join(sess, incr_comp_session, crate_info),
            Err(assembly) => assembly,
        };
        let asm = *ongoing_codegen
            .downcast::<Assembly>()
            .expect("in join_codegen: ongoing_codegen is not an Assembly");
        let asm_name = "";
        let serialized_asm_path = outputs.temp_path_for_cgu(OutputType::Bitcode, asm_name);
        let mut asm_out = std::fs::File::create(&serialized_asm_path)
            .expect("Could not create the temporary files necessary for building the assembly!");
        let krate = crate_info.local_crate_name.to_string();
        let phase = std::time::Instant::now();
        let mut v2 = cilly::Assembly::from_v1(&asm);
        v2.opt(&mut v2.fuel_from_env());
        cilly::utilis::record_timing(&format!("{krate}/opt"), phase);
        let phase = std::time::Instant::now();
        v2.typecheck();
        cilly::utilis::record_timing(&format!("{krate}/typecheck"), phase);
        asm_out
            .write_all(&postcard::to_stdvec(&v2).expect("Could not serialize the tmp assembly file!"))
            .expect("Could not save the tmp assembly file!");
        let modules = vec![CompiledModule {
            name: asm_name.into(),
            kind: ModuleKind::Regular,
            object: Some(serialized_asm_path),
            global_asm_object: None,
            bytecode: None,
            dwarf_object: None,
            llvm_ir: None,
            assembly: None,
        }];
        let compiled_modules = CompiledModules {
            modules,
            allocator_module: None,
        };
        (compiled_modules, WorkProductMap::default())
    }
    /// Collects all the files emmited by the codegen for a specific crate, and turns them into a .rlib file containg the serialized assembly IR and metadata.
    fn link(
        &self,
        sess: &Session,
        compiled_modules: CompiledModules,
        crate_info: CrateInfo,
        metadata: EncodedMetadata,
        outputs: &OutputFilenames,
    ) {
        use rustc_codegen_ssa::back::link::link_binary;
        link_binary(
            sess,
            &RlibArchiveBuilder,
            compiled_modules,
            crate_info,
            metadata,
            outputs,
            self.name(),
        );
    }
}
// Inspired by cranelifts glue code. Is responsible for turing the files produced by teh backend into
struct RlibArchiveBuilder;
impl ArchiveBuilderBuilder for RlibArchiveBuilder {
    fn new_archive_builder<'a>(&self, sess: &'a Session) -> Box<dyn ArchiveBuilder + 'a> {
        Box::new(ArArchiveBuilder::new(
            sess,
            &rustc_codegen_ssa::back::archive::DEFAULT_OBJECT_READER,
        ))
    }
    fn create_dll_import_lib(
        &self,
        _sess: &Session,
        _lib_name: &str,
        _dll_imports: std::vec::Vec<rustc_codegen_ssa::back::archive::ImportLibraryItem>,
        _tmpdir: &Path,
    ) {
        unimplemented!("creating dll imports is not supported");
    }
}
#[no_mangle]
/// Entrypoint of the codegen. This function starts the backend up, and returns a reference to it to rustc.
pub extern "Rust" fn __rustc_codegen_backend() -> Box<dyn CodegenBackend> {
    std::alloc::set_alloc_error_hook(custom_alloc_error_hook);
    Box::new(MyBackend)
}
pub use cilly::{DATA_PTR, ENUM_TAG, METADATA};
use std::alloc::Layout;

pub fn custom_alloc_error_hook(layout: Layout) {
    panic!("memory allocation of {} bytes failed", layout.size());
}

fn map_binop(op: &rustc_middle::mir::BinOp) -> cilly::BinOp {
    use rustc_middle::mir::BinOp::*;
    match op {
        Add | AddUnchecked | AddWithOverflow => cilly::BinOp::Add,
        Sub | SubUnchecked | SubWithOverflow => cilly::BinOp::Sub,
        Mul | MulUnchecked | MulWithOverflow => cilly::BinOp::Mul,
        Div => cilly::BinOp::Div,
        Rem => cilly::BinOp::Rem,
        BitXor => cilly::BinOp::XOr,
        BitOr => cilly::BinOp::Or,
        BitAnd => cilly::BinOp::And,
        Shl | ShlUnchecked => cilly::BinOp::Shl,
        Shr | ShrUnchecked => cilly::BinOp::Shr,
        _ => todo!(),
    }
}

/// The reference by which the entry point of a program calls `instance`.
fn entry_method<'tcx>(
    instance: rustc_middle::ty::Instance<'tcx>,
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> MethodRef {
    let sig = function_sig::sig_from_instance_(instance, ctx)
        .expect("Could not get the signature of the entrypoint.");
    let symbol = format!("{:?}", ctx.tcx().symbol_name(instance));
    MethodRef::new(
        *ctx.main_module(),
        ctx.alloc_string(symbol),
        ctx.alloc_sig(sig),
        MethodKind::Static,
        vec![].into(),
    )
}

/// Whether the crate `krate` was built by this backend, which is whether its library holds the backend's code.
fn has_backend_code(tcx: TyCtxt<'_>, krate: rustc_span::def_id::CrateNum) -> bool {
    let Some(rlib) = tcx.used_crate_source(krate).rlib.as_ref() else {
        return false;
    };
    let Ok(rlib) = std::fs::File::open(rlib) else {
        return false;
    };
    let mut archive = ar::Archive::new(std::io::BufReader::new(rlib));
    while let Some(Ok(entry)) = archive.next_entry() {
        if entry.header().identifier().ends_with(b".bc") {
            return true;
        }
    }
    false
}
