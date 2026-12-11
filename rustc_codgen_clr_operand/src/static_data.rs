use crate::constant::static_ty;
use cilly::{
    Access, Const, FnSig, Int, Interned, IntoAsmIndex, MethodDef, MethodDefIdx, MethodRef,
    StaticFieldDesc, Type,
    class::{DataTarget, StaticData},
    basic_block::BasicBlock,
    call,
    cil_node::V1Node,
    cil_root::V1Root,
    cil_tree::CILTree,
    cilnode::MethodKind,
    method::{Method, MethodType},
    utilis::encode,
    v2::CILNode,
};
use rustc_codegen_clr_call::CallInfo;
pub use rustc_codegen_clr_ctx::MethodCompileCtx;
use rustc_codegen_clr_ctx::function_name;
use rustc_codegen_clr_type::{GetTypeExt, align_of, r#type::fixed_array};
use rustc_middle::{
    mir::interpret::{AllocId, Allocation, GlobalAlloc},
    ty::{Instance, List, TypingEnv},
};
use rustc_span::def_id::DefId;

pub fn add_static(def_id: DefId, ctx: &mut MethodCompileCtx<'_, '_>) -> Interned<CILNode> {
    let field = static_field(def_id, ctx);
    let ptr = ctx.static_addr(field);
    ctx.cast_ptr(ptr, Int::U8)
}
/// The static field a Rust static is, declared or defined in the assembly as the static asks.
fn static_field(def_id: DefId, ctx: &mut MethodCompileCtx<'_, '_>) -> StaticFieldDesc {
    let main_module_id = ctx.main_module();
    let symbol = ctx
        .tcx()
        .symbol_name(Instance::new_raw(def_id, List::empty()))
        .to_string();
    let name = ctx.alloc_string(symbol.clone());
    assert!(
        ctx.is_unit() || !ctx.tcx().is_foreign_item(def_id),
        "a static of a C library ({symbol}) can be named only by a crate compiled to objects"
    );
    let thread_local = ctx
        .tcx()
        .codegen_fn_attrs(def_id)
        .flags
        .contains(rustc_middle::middle::codegen_fn_attrs::CodegenFnAttrFlags::THREAD_LOCAL);
    let tpe = static_type(def_id, ctx);
    let field = StaticFieldDesc::new(*main_module_id, name, tpe);
    if ctx.is_unit() && !ctx.defines_static(name) {
        // Another object of the program defines and initialises it: another crate's, the one of this crate
        // the static is an item of, or a C library's.
        ctx.add_static(tpe, symbol, thread_local, main_module_id, None, false);
        ctx.declare_foreign_static(name);
        return field;
    }
    let alloc = ctx.tcx().eval_static_initializer(def_id).unwrap();
    let align = alloc.0.align.bytes().max(1);
    if !is_nested(def_id, ctx) {
        let ty = static_ty(def_id, ctx.tcx());
        assert_eq!(align, align_of(ty, ctx.tcx()));
        assert!(ty.is_sized(ctx.tcx(), TypingEnv::fully_monomorphized()));
    }
    // The first use of a static makes its first value. Statics can point at each other in a circle, so one is met
    // again while its own value is made: it is in the module by then, and only its address is wanted.
    let met = ctx.class_mut(main_module_id).has_static_field(name, tpe);
    ctx.add_static(tpe, symbol.clone(), thread_local, main_module_id, None, false);
    if ctx.is_unit() {
        ctx.export_static(name);
    }
    if met {
        return field;
    }
    if thread_local {
        // Each thread makes its own copy, by code it runs when it starts.
        let ptr = ctx.static_addr(field);
        let ptr = ctx.cast_ptr(ptr, Int::U8);
        let initialzer = allocation_initializer_method(&alloc.0, &symbol, ctx, ptr, true);
        let root = ctx.alloc_root(cilly::CILRoot::call(*initialzer, []));
        ctx.add_tcctor(&[root]);
    } else if alloc.0.len() != 0 {
        let data = allocation_data(&alloc.0, ctx);
        ctx.set_static_data(field, data);
    }
    field
}
/// The first value of an allocation as data: its bytes, and what each of its pointers points to.
fn allocation_data(alloc: &Allocation, ctx: &mut MethodCompileCtx<'_, '_>) -> StaticData {
    let mut bytes: Box<[u8]> = alloc
        .inspect_with_uninit_and_ptr_outside_interpreter(0..alloc.len())
        .into();
    let mut pointers = Vec::new();
    for (offset, prov) in alloc.provenance().ptrs().iter() {
        let at = offset.bytes_usize();
        // The bytes the pointer lies in say how far into its target it points.
        let into = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let offset = u32::try_from(at).unwrap();
        if let GlobalAlloc::TypeId { .. } = ctx.tcx().global_alloc(prov.alloc_id()) {
            // The bytes at this offset are the hash already: only the provenance is dropped.
            continue;
        }
        match allocation_place(prov.alloc_id().0.into(), ctx) {
            Place::Static(field) | Place::RustStatic(field) => {
                pointers.push((offset, DataTarget::Static(ctx.alloc_sfld(field)), into));
            }
            Place::Function(function) => pointers.push((offset, DataTarget::Function(function), into)),
            Place::Bytes(target) => pointers.push((offset, DataTarget::Bytes(target), into)),
            // An allocation of no size is at any address aligned as it asks.
            Place::Dangling(align) => bytes[at..at + 8].copy_from_slice(&(align + into).to_le_bytes()),
        }
    }
    StaticData {
        bytes,
        pointers,
        align: u32::try_from(alloc.align.bytes().max(1)).unwrap(),
        writable: alloc.mutability.is_mut(),
    }
}
/// A static made for a part of another static's initialiser that can be written to. It has an address and bytes,
/// but neither a name nor a Rust type.
fn is_nested(def_id: DefId, ctx: &MethodCompileCtx<'_, '_>) -> bool {
    matches!(
        ctx.tcx().def_kind(def_id),
        rustc_hir::def::DefKind::Static { nested: true, .. }
    )
}
/// The type a static is held as: its Rust type, or for a nested static one that holds its bytes.
fn static_type(def_id: DefId, ctx: &mut MethodCompileCtx<'_, '_>) -> Type {
    if is_nested(def_id, ctx) {
        let alloc = ctx.tcx().eval_static_initializer(def_id).unwrap();
        return bytes_type(&alloc.0, ctx);
    }
    ctx.type_from_cache(static_ty(def_id, ctx.tcx()))
}
fn alloc_default_type(alloc_id: u64, ctx: &mut MethodCompileCtx<'_, '_>) -> Type {
    let alloc = match ctx
        .tcx()
        .global_alloc(AllocId(alloc_id.try_into().expect("0 alloc id?")))
    {
        GlobalAlloc::Memory(alloc) => alloc,
        GlobalAlloc::Static(def_id) => return static_type(def_id, ctx),
        // A vtable is an array of words, and a function is read through a pointer by nobody.
        GlobalAlloc::VTable(..) | GlobalAlloc::Function { .. } => return Type::Int(Int::USize),
        GlobalAlloc::TypeId { .. } => unreachable!("a type id's allocation has no bytes"),
    };
    bytes_type(&alloc.0.0, ctx)
}
/// A type of the size and alignment of an allocation: an array of the integer its alignment asks for.
fn bytes_type(alloc: &Allocation, ctx: &mut MethodCompileCtx<'_, '_>) -> Type {
    // The bounds are inclusive: an allocation aligned to 8 is held by `u64`s, and only a larger one is not.
    let tpe = match alloc.align.bytes() {
        ..=1 => Int::U8,
        ..=2 => Int::U16,
        ..=4 => Int::U32,
        ..=8 => Int::U64,
        // A static that is data is aligned by its own declaration, whatever its type.
        _ => {
            Int::U64
        }
    };
    let arr_size = alloc.len() as u64;
    if arr_size == 0 {
        return Type::Void;
    }
    let size = tpe.size().unwrap_or(8) as u64;
    let tpe = fixed_array(
        ctx,
        Type::Int(tpe),
        arr_size.div_ceil(size),
        arr_size.next_multiple_of(size),
        tpe.size().unwrap_or(8) as u64,
    );
    Type::ClassRef(tpe)
}
/// Where an allocation of the compiler is in the program.
enum Place {
    /// A static made for the allocation.
    Static(StaticFieldDesc),
    /// A static of the Rust program.
    RustStatic(StaticFieldDesc),
    Function(Interned<MethodRef>),
    /// Bytes with no pointer among them and no alignment to keep.
    Bytes(Interned<Box<[u8]>>),
    /// An allocation of no size: any address with this alignment.
    Dangling(u64),
}
/// The address of the allocation `alloc_id`, as a pointer to `tpe` when a static is made for it.
pub fn add_allocation(
    alloc_id: u64,
    ctx: &mut MethodCompileCtx<'_, '_>,
    tpe: Interned<Type>,
) -> Interned<CILNode> {
    match allocation_place(alloc_id, ctx) {
        Place::Static(field) => {
            let addr = ctx.static_addr(field);
            ctx.cast_ptr(addr, tpe)
        }
        Place::RustStatic(field) => {
            let addr = ctx.static_addr(field);
            ctx.cast_ptr(addr, Int::U8)
        }
        Place::Function(function) => {
            let address = ctx.alloc_node(CILNode::LdFtn(function));
            ctx.cast_ptr(address, Int::U8)
        }
        Place::Bytes(data) => {
            let tpe = ctx.alloc_type(Type::Int(Int::U8));
            ctx.alloc_node(Const::ByteBuffer { data, tpe })
        }
        Place::Dangling(align) => ctx.alloc_node(Const::USize(align)),
    }
}
/// Finds the allocation `alloc_id` in the program, and puts it there first if this is its first use.
fn allocation_place(alloc_id: u64, ctx: &mut MethodCompileCtx<'_, '_>) -> Place {
    let const_allocation = match ctx
        .tcx()
        .global_alloc(AllocId(alloc_id.try_into().expect("0 alloc id?")))
    {
        GlobalAlloc::Memory(alloc) => alloc,
        GlobalAlloc::Static(def_id) => return Place::RustStatic(static_field(def_id, ctx)),
        global_alloc @ GlobalAlloc::VTable(..) => {
            // A vtable is an allocation of the compiler's own: words, and the addresses of functions.
            let (ty, principal) = global_alloc.unwrap_vtable();
            let ty = ctx.monomorphize(ty);
            let principal = principal
                .map(|principal| ctx.tcx().instantiate_bound_regions_with_erased(principal));
            let vtable = ctx.tcx().vtable_allocation((ty, principal));
            return allocation_place(vtable.0.get(), ctx);
        }
        GlobalAlloc::Function { instance } => {
            let call_info = CallInfo::sig_from_instance_(instance, ctx);
            let name = function_name(ctx.tcx().symbol_name(instance));
            let function = MethodRef::new(
                *ctx.main_module(),
                ctx.alloc_string(name),
                ctx.alloc_sig(call_info.sig().clone()),
                MethodKind::Static,
                vec![].into(),
            );
            return Place::Function(ctx.alloc_methodref(function));
        }
        GlobalAlloc::TypeId { .. } => unreachable!("a type id's allocation has no bytes"),
    };
    let const_allocation = const_allocation.inner();
    let bytes: &[u8] =
        const_allocation.inspect_with_uninit_and_ptr_outside_interpreter(0..const_allocation.len());
    let align = const_allocation.align.bytes().max(1);
    if const_allocation.len() == 0 {
        return Place::Dangling(align);
    }
    // Bytes nothing writes are shared by every allocation that holds the same ones; one that can be written (an
    // atomic or a cell a static points to) is a static of its own.
    if const_allocation.provenance().ptrs().is_empty() && align <= 1 && const_allocation.mutability.is_not() {
        return Place::Bytes(ctx.alloc_const_data(bytes));
    }
    // Alloc ids are not unique across crates, and two codegen units of a crate each have their own copy of an
    // allocation. The hash covers the bytes but not what the allocation's pointers point to (two `&str`s of one
    // length have the same bytes), so the name carries the crate's salt and the id too.
    let alloc_name = format!(
        "al_{}_{}_{}_{}",
        encode(ctx.crate_salt()),
        encode(alloc_id),
        encode(calculate_hash(&bytes)),
        const_allocation.len()
    );
    let name = ctx.alloc_string(alloc_name.clone());
    let stored = bytes_type(const_allocation, ctx);
    let main_module_id = ctx.main_module();
    let field = StaticFieldDesc::new(*main_module_id, name, stored);
    // An allocation can point to itself, or to one that points back: it is in the module before its value is made.
    if ctx.class_mut(main_module_id).has_static_field(name, stored) {
        return Place::Static(field);
    }
    ctx.add_static(stored, &*alloc_name, false, main_module_id, None, false);
    let data = allocation_data(const_allocation, ctx);
    ctx.set_static_data(field, data);
    Place::Static(field)
}
pub fn add_const_value(asm: &mut cilly::Assembly, bytes: u128) -> StaticFieldDesc {
    let uint8_ptr = Type::Int(Int::U128);
    let main_module_id = asm.main_module();
    let alloc_fld = format!("a_{bytes:x}");
    let alloc_fld_name = asm.alloc_string(alloc_fld.clone());

    let field_desc = StaticFieldDesc::new(*asm.main_module(), alloc_fld_name, Type::Int(Int::U128));

    let main_module = asm.class_mut(main_module_id);
    if main_module.has_static_field(alloc_fld_name, field_desc.tpe()) {
        return field_desc;
    }
    asm.add_static(uint8_ptr, alloc_fld, false, main_module_id, None, false);
    let cst = V1Node::const_u128(bytes, asm);

    let field = asm.alloc_sfld(field_desc);
    let val = cilly::CILNode::from_v1(&cst, asm);
    let val = asm.alloc_node(val);
    let set = asm.alloc_root(cilly::CILRoot::SetStaticField { field, val });

    asm.add_cctor(&[set]);

    field_desc
}
fn alloc_buff(align: u64, asm: &mut cilly::Assembly, len: usize) -> V1Node {
    if align > 8 {
        let aligned_alloc = MethodRef::aligned_alloc(asm);
        Box::new(call!(
            asm.alloc_methodref(aligned_alloc),
            [
                V1Node::V2(asm.alloc_node(Const::USize(len as u64))),
                V1Node::V2(asm.alloc_node(Const::USize(align)))
            ]
        ))
        .cast_ptr(asm.nptr(Type::Int(Int::U8)))
    } else {
        let alloc = MethodRef::alloc(asm);
        Box::new(call!(
            asm.alloc_methodref(alloc),
            [V1Node::V2(asm.alloc_node(Const::ISize(
                i64::try_from(len as u64).expect("Static alloc too big")
            )))]
        ))
        .cast_ptr(asm.nptr(Type::Int(Int::U8)))
    }
}
fn allocation_initializer_method(
    const_allocation: &Allocation,
    name: &str,
    ctx: &mut MethodCompileCtx<'_, '_>,
    ptr: Interned<CILNode>,
    void_ret: bool,
) -> MethodDefIdx {
    let bytes: &[u8] =
        const_allocation.inspect_with_uninit_and_ptr_outside_interpreter(0..const_allocation.len());
    let ptrs = const_allocation.provenance().ptrs();
    let mut trees: Vec<CILTree> = Vec::new();

    //trees.push(CILRoot::debug(&format!("Preparing to initialize allocation with size {}",bytes.len())).into());
    trees.push(
        V1Root::STLoc {
            local: 0,
            tree: ptr.into(),
        }
        .into(),
    );
    trees.push(
        V1Root::CpBlk {
            dst: Box::new(V1Node::LDLoc(0)),
            src: Box::new(V1Node::V2(ctx.bytebuffer(bytes, Int::U8))),
            len: Box::new(V1Node::V2(ctx.alloc_node(Const::USize(bytes.len() as u64)))),
        }
        .into(),
    );

    if !ptrs.is_empty() {
        for (offset, prov) in ptrs.iter() {
            let offset = u32::try_from(offset.bytes_usize()).unwrap();
            // Check if this allocation is a function
            let reloc_target_alloc = ctx.tcx().global_alloc(prov.alloc_id());
            if let GlobalAlloc::Function {
                instance: finstance,
            } = reloc_target_alloc
            {
                // If it is a function, patch its pointer up.
                let mut ctx = MethodCompileCtx::new(ctx.tcx(), None, finstance, ctx);
                let call_info = CallInfo::sig_from_instance_(finstance, &mut ctx);
                let function_name = function_name(ctx.tcx().symbol_name(finstance));
                let mref = MethodRef::new(
                    *ctx.main_module(),
                    ctx.alloc_string(function_name),
                    ctx.alloc_sig(call_info.sig().clone()),
                    MethodKind::Static,
                    vec![].into(),
                );
                trees.push(
                    V1Root::STIndISize(
                        (V1Node::LDLoc(0)
                            + V1Node::V2(ctx.alloc_node(Const::USize(offset.into()))))
                        .cast_ptr(ctx.nptr(Type::Int(Int::USize))),
                        V1Node::LDFtn(ctx.alloc_methodref(mref)).cast_ptr(Type::Int(Int::USize)),
                    )
                    .into(),
                );
            } else if let GlobalAlloc::TypeId { .. } = reloc_target_alloc {
                // The bytes at this offset are the hash already: only the provenance is dropped.
            } else {
                let tpe = alloc_default_type(prov.alloc_id().0.into(), ctx);
                let tpe = ctx.alloc_type(tpe);
                let ptr_alloc = add_allocation(prov.alloc_id().0.into(), ctx, tpe);
                // The bytes the pointer lies in say how far into its target it points.
                let at = offset as usize;
                let into = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
                let into = V1Node::V2(ctx.alloc_node(Const::USize(into)));

                trees.push(
                    V1Root::STIndISize(
                        (V1Node::LDLoc(0)
                            + V1Node::V2(ctx.alloc_node(Const::USize(offset.into()))))
                        .cast_ptr(ctx.nptr(Type::Int(Int::USize))),
                        Into::<V1Node>::into(ptr_alloc).cast_ptr(Type::Int(Int::USize)) + into,
                    )
                    .into(),
                );
            }
        }
    }
    //trees.push(CILRoot::debug(&format!("Finished initializing an allocation with size {}",bytes.len())).into());
    if void_ret {
        trees.push(V1Root::VoidRet.into());
    } else {
        trees.push(
            V1Root::Ret {
                tree: V1Node::LDLoc(0),
            }
            .into(),
        );
    }
    let uint8_ptr = ctx.nptr(Type::Int(Int::U8));
    let ret = if void_ret { Type::Void } else { uint8_ptr };
    let uint8_ptr_idx = ctx.alloc_type(uint8_ptr);
    let init_method = Method::new(
        Access::Private,
        MethodType::Static,
        FnSig::new([], ret),
        &format!("init_{name}"),
        vec![(Some("alloc_ptr".into_idx(ctx)), uint8_ptr_idx)],
        vec![BasicBlock::new(trees, 0, None)],
        vec![],
        ctx,
    );
    let main_module_id = ctx.main_module();
    let init_method = MethodDef::from_v1(&init_method, ctx, main_module_id);
    ctx.new_method(init_method)
}
fn calculate_hash<T: std::hash::Hash>(t: &T) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut s = DefaultHasher::new();
    t.hash(&mut s);
    s.finish()
}
