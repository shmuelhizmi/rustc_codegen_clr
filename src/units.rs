//! One object file for each codegen unit of a crate.
//!
//! The compiler's own driver (`rustc_codegen_ssa`) runs the build: it has each unit lowered in turn on the thread
//! that holds the compiler's data, hands the lowered unit to a worker thread that writes its C and runs the C
//! compiler, and, in an incremental build, takes the object of a unit nothing changed in from the last build
//! and has neither done. Every unit is a C program part of its own (`cilly::builtins::unit`): what it does not
//! define, another unit of this crate or of another does.
use std::path::PathBuf;

use cilly::Assembly;
use rustc_ast::expand::allocator::AllocatorMethod;
use rustc_codegen_ssa::{
    back::{
        lto::ThinModule,
        write::{
            CodegenContext, FatLtoInput, ModuleConfig, SharedEmitter, TargetMachineFactoryFn,
            ThinLtoInput,
        },
    },
    traits::{ExtraBackendMethods, WriteBackendMethods},
    CompiledModule, ModuleCodegen,
};
use rustc_codegen_clr_ctx::MethodCompileCtx;
use rustc_data_structures::profiling::SelfProfilerRef;
use rustc_errors::{DiagCtxt, DiagCtxtHandle};
use rustc_middle::{dep_graph::WorkProduct, mono::MonoItem, ty::TyCtxt};
use rustc_session::{
    config::{OptLevel, OutputFilenames, OutputType},
    Session,
};
use rustc_span::Symbol;

use crate::assembly;

/// The backend as the compiler's driver sees it.
#[derive(Clone, Copy)]
pub(crate) struct Units;

/// The lowered code of one codegen unit, as a worker thread takes it.
pub(crate) struct Unit {
    asm: Assembly,
    /// Whether the object carries debug information.
    debug: bool,
    /// The name the unit's phase timings carry: the crate's, then the unit's own.
    timed_as: String,
}

/// An assembly for one unit named `name`, with nothing in it yet.
fn empty_unit(tcx: TyCtxt<'_>, name: &str) -> Assembly {
    use std::hash::{Hash, Hasher};
    let mut asm = Assembly::default();
    // The statics an assembly names by its own numbers are told apart from every other unit's by the unit's name,
    // which no other unit of the program has.
    let mut salt = rustc_data_structures::fx::FxHasher::default();
    (tcx.stable_crate_id(rustc_span::def_id::LOCAL_CRATE).as_u64(), name).hash(&mut salt);
    asm.set_crate_salt(salt.finish());
    let _ = cilly::utilis::get_environ(&mut asm);
    asm.set_unit();
    asm
}

fn unit(tcx: TyCtxt<'_>, asm: Assembly, name: &str) -> Unit {
    Unit {
        asm,
        debug: tcx.sess.opts.debuginfo != rustc_session::config::DebugInfo::None,
        // An incremental build names its units by a hash alone.
        timed_as: format!("{}:{name}", tcx.crate_name(rustc_span::def_id::LOCAL_CRATE)),
    }
}

/// Lowers the codegen unit `name`.
fn lower(tcx: TyCtxt<'_>, name: Symbol) -> Unit {
    let phase = std::time::Instant::now();
    let cgu = tcx.codegen_unit(name);
    let mut asm = empty_unit(tcx, name.as_str());
    let items = cgu.items_in_deterministic_order(tcx);
    // A static is defined by the unit it is an item of, and only named by every other.
    for (item, _) in &items {
        if let MonoItem::Static(_) = item {
            let symbol = asm.alloc_string(item.symbol_name(tcx).name);
            asm.define_static(symbol);
        }
    }
    for (item, data) in items {
        if assembly::is_c_runtime_function(item, tcx) {
            continue;
        }
        assembly::add_item(&mut asm, item, tcx).expect("Could not add function");
        assembly::set_linkage(&mut asm, item, data.linkage, tcx);
    }
    if cgu.is_primary() {
        add_entry(&mut asm, tcx);
    }
    let unit = unit(tcx, asm, name.as_str());
    cilly::utilis::record_timing(&format!("{}/lower", unit.timed_as), phase);
    unit
}

/// The start of the program, in the unit of a program's own crate that the compiler names for it: `main` as C
/// has it, which runs what `lang_start` of the standard library runs for Rust's.
pub(crate) fn add_entry(asm: &mut Assembly, tcx: TyCtxt<'_>) {
    let Some((main_def, rustc_session::config::EntryFnType::Main { sigpipe })) = tcx.entry_fn(())
    else {
        return;
    };
    let penv = rustc_middle::ty::TypingEnv::fully_monomorphized();
    let main = rustc_middle::ty::Instance::mono(tcx, main_def);
    let mut ctx = MethodCompileCtx::new(tcx, None, main, asm);
    let main_ref = crate::entry_method(main, &mut ctx);
    let start = tcx.lang_items().start_fn().filter(|start| {
        *crate::config::C_OBJECTS
            || (*crate::config::C_MODE && crate::has_backend_code(tcx, start.krate))
    });
    let Some(start) = start else {
        cilly::entrypoint::wrapper(main_ref, asm);
        return;
    };
    // A C program starts as a native one does: `lang_start`, instantiated for what `main` returns, sets the
    // runtime up, runs `main` and turns its result into the exit code. A standard library some other backend
    // built has no `lang_start` for this one to call: `main` is called directly.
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
    let start_ref = crate::entry_method(start, &mut ctx);
    cilly::entrypoint::start_wrapper(start_ref, main_ref, sigpipe, asm);
}

/// Turns a lowered unit into its object file: the C of the unit, then the C compiler.
fn compile(outputs: &OutputFilenames, module: ModuleCodegen<Unit>) -> Result<CompiledModule, String> {
    let ModuleCodegen { name, module_llvm: Unit { mut asm, debug, timed_as }, kind, .. } = module;
    let phase = std::time::Instant::now();
    asm.rust_void();
    asm.opt(&mut asm.fuel_from_env());
    cilly::utilis::record_timing(&format!("{timed_as}/opt"), phase);
    let phase = std::time::Instant::now();
    cilly::builtins::unit::finish(&mut asm);
    cilly::utilis::record_timing(&format!("{timed_as}/finish"), phase);
    let object = outputs.temp_path_for_cgu(OutputType::Object, &name);
    cilly::c_exporter::CExporter::export_unit(&asm, &timed_as, &object.with_extension("c"), &object, debug)
        .map_err(|err| err.to_string())?;
    Ok(CompiledModule {
        name,
        kind,
        object: Some(object),
        global_asm_object: None,
        dwarf_object: None,
        bytecode: None,
        assembly: None,
        llvm_ir: None,
    })
}

impl ExtraBackendMethods for Units {
    type Module = Unit;

    /// The allocator shim: the functions the standard library allocates through, handed on to the default
    /// allocator, in a unit of the crate the compiler asks it of.
    fn codegen_allocator<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        module_name: &str,
        methods: &[AllocatorMethod],
    ) -> Unit {
        use rustc_ast::expand::allocator::{
            default_fn_name, global_fn_name, AllocatorTy, NO_ALLOC_SHIM_IS_UNSTABLE,
        };
        use rustc_symbol_mangling::mangle_internal_symbol;
        let mut asm = empty_unit(tcx, module_name);
        for method in methods {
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
        unit(tcx, asm, module_name)
    }

    fn compile_codegen_unit(
        &self,
        tcx: TyCtxt<'_>,
        cgu_name: Symbol,
        _bitcode_needed: bool,
    ) -> (ModuleCodegen<Unit>, u64) {
        let start = std::time::Instant::now();
        // The task is what an incremental build asks about: a unit whose task reads nothing that changed is
        // not lowered again, and its object is the last build's.
        let dep_node = tcx.codegen_unit(cgu_name).codegen_dep_node(tcx);
        let (module, _) = tcx.dep_graph.with_task(
            dep_node,
            tcx,
            || ModuleCodegen::new_regular(cgu_name.as_str().to_owned(), lower(tcx, cgu_name)),
            Some(rustc_middle::dep_graph::hash_result),
        );
        // The driver takes the time a unit took to lower for what it will cost to compile.
        (module, start.elapsed().as_nanos() as u64)
    }
}

impl WriteBackendMethods for Units {
    type Module = Unit;
    type ModuleBuffer = std::convert::Infallible;
    type TargetMachine = ();
    type ThinData = std::convert::Infallible;

    fn target_machine_factory(&self, _: &Session, _: OptLevel) -> TargetMachineFactoryFn<Self> {
        std::sync::Arc::new(|_, _| ())
    }

    fn optimize_and_codegen_fat_lto(
        _: &Session,
        _: &CodegenContext,
        _: &SharedEmitter,
        _: TargetMachineFactoryFn<Self>,
        _: &[String],
        _: &[PathBuf],
        _: Vec<FatLtoInput<Self>>,
    ) -> CompiledModule {
        unreachable!("the backend says it has no link-time optimisation")
    }

    fn run_thin_lto(
        _: &CodegenContext,
        _: &SelfProfilerRef,
        _: DiagCtxtHandle<'_>,
        _: &[String],
        _: &[PathBuf],
        _: Vec<ThinLtoInput<Self>>,
    ) -> (Vec<ThinModule<Self>>, Vec<WorkProduct>) {
        unreachable!("the backend says it has no link-time optimisation")
    }

    /// The C compiler optimises, when it is one that does.
    fn optimize(
        _: &CodegenContext,
        _: &SelfProfilerRef,
        _: &SharedEmitter,
        _: &mut ModuleCodegen<Unit>,
        _: &ModuleConfig,
    ) {
    }

    fn optimize_and_codegen_thin(
        _: &CodegenContext,
        _: &SelfProfilerRef,
        _: &SharedEmitter,
        _: TargetMachineFactoryFn<Self>,
        _: ThinModule<Self>,
    ) -> CompiledModule {
        unreachable!("the backend says it has no link-time optimisation")
    }

    fn codegen(
        cgcx: &CodegenContext,
        _: &SelfProfilerRef,
        shared_emitter: &SharedEmitter,
        module: ModuleCodegen<Unit>,
        _: &ModuleConfig,
    ) -> CompiledModule {
        let dcx = DiagCtxt::new(Box::new(shared_emitter.clone()));
        compile(&cgcx.output_filenames, module).unwrap_or_else(|err| dcx.handle().fatal(err))
    }

    fn serialize_module(_: Unit, _: bool) -> Self::ModuleBuffer {
        unreachable!("the backend says it has no link-time optimisation")
    }
}
