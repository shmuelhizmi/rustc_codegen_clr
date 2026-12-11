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

use rustc_data_structures::unord::UnordSet;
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
    /// Compiles a crate, and returns its in-memory representaion as a .NET assembly.
    fn codegen_crate<'a>(&self, tcx: TyCtxt<'_>) -> Box<dyn Any> {
        let phase = std::time::Instant::now();
        let cgus = tcx.collect_and_partition_mono_items(());
        let krate = tcx.crate_name(rustc_span::def_id::LOCAL_CRATE);
        cilly::utilis::record_timing(&format!("{krate}/collect"), phase);
        let phase = std::time::Instant::now();

        let mut asm = Assembly::default();
        asm.set_crate_salt(tcx.stable_crate_id(rustc_span::def_id::LOCAL_CRATE).as_u64());
        let _ = cilly::utilis::get_environ(&mut asm);

        if *config::C_OBJECTS {
            asm.set_unit();
        }
        // An item every codegen unit has its own copy of is compiled once.
        let mut added = rustc_data_structures::fx::FxHashSet::default();
        for cgu in cgus.codegen_units {
            for (item, data) in cgu.items() {
                if !added.insert(*item) || assembly::is_c_runtime_function(*item, tcx) {
                    continue;
                }
                assembly::add_item(&mut asm, *item, tcx).expect("Could not add function");
                if asm.is_unit() {
                    assembly::set_linkage(&mut asm, *item, data.linkage, tcx);
                }
            }
        }

        if let Some((main_def, rustc_session::config::EntryFnType::Main { sigpipe })) =
            tcx.entry_fn(())
        {
            let penv = rustc_middle::ty::TypingEnv::fully_monomorphized();
            let main = rustc_middle::ty::Instance::mono(tcx, main_def);
            let mut ctx = MethodCompileCtx::new(tcx, None, main, &mut asm);
            let main_ref = entry_method(main, &mut ctx);
            let start = tcx
                .lang_items()
                .start_fn()
                .filter(|start| {
                    *config::C_OBJECTS || (*config::C_MODE && has_backend_code(tcx, start.krate))
                });
            if let Some(start) = start {
                // A C program starts as a native one does: `lang_start`, instantiated for what `main` returns,
                // sets the runtime up, runs `main` and turns its result into the exit code. A standard library
                // some other backend built has no `lang_start` for this one to call: `main` is called directly.
                let main_ret = tcx.fn_sig(main_def).no_bound_vars().unwrap().output();
                let main_ret = tcx.normalize_erasing_regions(
                    penv,
                    rustc_middle::ty::Unnormalized::new_wip(main_ret.no_bound_vars().unwrap()),
                );
                let start = rustc_middle::ty::Instance::expect_resolve(
                    tcx,
                    penv,
                    start,
                    tcx.mk_args(&[main_ret.into()]),
                    rustc_span::DUMMY_SP,
                );
                let start_ref = entry_method(start, &mut ctx);
                cilly::entrypoint::start_wrapper(start_ref, main_ref, sigpipe, &mut asm);
            } else {
                cilly::entrypoint::wrapper(main_ref, &mut asm);
            }
        }
        if asm.is_unit() {
            add_allocator_shim(&mut asm, tcx);
        }
        cilly::utilis::record_timing(&format!("{krate}/lower"), phase);
        Box::new(asm)
    }

    fn target_config(&self, sess: &EarlySession) -> rustc_codegen_ssa::TargetConfig {
        use rustc_span::sym;
        // FIXME return the actually used target features. this is necessary for #[cfg(target_feature)]
        let target_features = match sess.target.arch {
            // No vector feature is named, so a crate that asks takes its plain code: that is what a C compiler
            // makes fast, and vector intrinsics are run one element at a time here.
            Arch::X86_64 if sess.target.os != Os::None => {
                vec![sym::fxsr, rustc_span::Symbol::intern("x87")]
            }
            Arch::AArch64 => match &sess.target.os {
                Os::None => vec![],
                // On macOS the aes, sha2 and sha3 features are enabled by default and ring
                // fails to compile on macOS when they are not present.
                Os::MacOs => vec![sym::neon, sym::aes, sym::sha2, sym::sha3],
                // AArch64 mandates Neon support
                _ => vec![sym::neon],
            },
            _ => vec![],
        };
        rustc_codegen_ssa::TargetConfig {
            internal_target_features: UnordSet::from_iter(target_features),
            has_reliable_f16: false,
            has_reliable_f16_math: false,
            has_reliable_f16b: false,
            has_reliable_f128: false,
            has_reliable_f128_math: false,
        }
    }
    /// Saves an in-memory assemably to codegen specific IR in a .bc file.
    fn join_codegen(
        &self,
        ongoing_codegen: Box<dyn Any>,
        sess: &Session,
        _incr_comp_session: Option<&IncrCompSession>,
        outputs: &OutputFilenames,
        crate_info: &CrateInfo,
    ) -> (CompiledModules, WorkProductMap) {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            use std::io::Write;
            let asm = *ongoing_codegen
                .downcast::<Assembly>()
                .expect("in join_codegen: ongoing_codegen is not an Assembly");
            let asm_name = "";
            let serialized_asm_path = outputs.temp_path_for_cgu(OutputType::Bitcode, asm_name);
            //std::fs::create_dir_all(&serialized_asm_path).expect("Could not create the directory temporary files are supposed to be in.");

            let mut asm_out = std::fs::File::create(&serialized_asm_path).expect(
                "Could not create the temporary files necessary for building the assembly!",
            );
            let krate = crate_info.local_crate_name.to_string();
            let phase = std::time::Instant::now();
            let mut v2 = cilly::Assembly::from_v1(&asm);
            v2.opt(&mut v2.fuel_from_env());
            cilly::utilis::record_timing(&format!("{krate}/opt"), phase);
            let phase = std::time::Instant::now();
            v2.typecheck();
            cilly::utilis::record_timing(&format!("{krate}/typecheck"), phase);
            let object = if v2.is_unit() {
                // The crate becomes an object file here, and the native linker links the program.
                drop(asm_out);
                let object = outputs.temp_path_for_cgu(OutputType::Object, asm_name);
                let phase = std::time::Instant::now();
                cilly::builtins::unit::finish(&mut v2);
                cilly::utilis::record_timing(&format!("{krate}/finish"), phase);
                let debug = sess.opts.debuginfo != rustc_session::config::DebugInfo::None;
                cilly::c_exporter::CExporter::export_unit(
                    &v2,
                    &object.with_extension("c"),
                    &object,
                    debug,
                )
                .unwrap_or_else(|err| sess.dcx().fatal(format!("{err}")));
                object
            } else {
                asm_out
                    .write_all(
                        &postcard::to_stdvec(&v2)
                            .expect("Could not serialize the tmp assembly file!"),
                    )
                    .expect("Could not save the tmp assembly file!");
                serialized_asm_path
            };
            let modules = vec![CompiledModule {
                name: asm_name.into(),
                kind: ModuleKind::Regular,
                object: Some(object),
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
        }))
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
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

/// The allocator shim of a program whose crates are each compiled on their own: the functions the standard
/// library allocates through, handed on to the default allocator, in the object of the crate rustc asks it of.
fn add_allocator_shim(asm: &mut Assembly, tcx: TyCtxt<'_>) {
    use rustc_ast::expand::allocator::{
        default_fn_name, global_fn_name, AllocatorTy, NO_ALLOC_SHIM_IS_UNSTABLE,
    };
    use rustc_symbol_mangling::mangle_internal_symbol;
    let Some(kind) = rustc_codegen_ssa::base::allocator_kind_for_codegen(tcx) else {
        return;
    };
    for method in rustc_codegen_ssa::base::allocator_shim_contents(tcx, kind) {
        let words = method
            .inputs
            .iter()
            .map(|input| match input.ty {
                AllocatorTy::Layout => 2,
                _ => 1,
            })
            .sum();
        asm.add_forwarder(cilly::asm::Forwarder {
            symbol: mangle_internal_symbol(tcx, &global_fn_name(method.name)),
            target: Some(mangle_internal_symbol(tcx, &default_fn_name(method.name))),
            words,
            returns: matches!(method.output, AllocatorTy::ResultPtr),
        });
    }
    // The marker a program calls to say it relies on this shim.
    asm.add_forwarder(cilly::asm::Forwarder {
        symbol: mangle_internal_symbol(tcx, NO_ALLOC_SHIM_IS_UNSTABLE),
        target: None,
        words: 0,
        returns: false,
    });
}
