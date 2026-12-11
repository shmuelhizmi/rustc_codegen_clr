use std::num::NonZeroU8;

use crate::{
    Access, BasicBlock, CILNode, CILRoot, Const, MethodDef, MethodDefIdx, MethodImpl, Type,
    {cilnode::MethodKind, Assembly, Int, MethodRef},
};

/// Creates a wrapper method around entypoint represented by `Interned<MethodRef>`
pub fn wrapper(entrypoint: MethodRef, asm: &mut Assembly) -> MethodDefIdx {
    let uint8_ptr = asm.nptr(Type::Int(Int::U8));
    let uint8_ptr_idx = asm.alloc_type(uint8_ptr);
    let uint8_ptr_ptr = asm.nptr(uint8_ptr);

    let entry_sig = asm[entrypoint.sig()].clone();
    let main_module = asm.main_module();
    let entrypoint_name = asm.alloc_string("entrypoint");
    let entrypoint = asm.alloc_methodref(entrypoint);
    // TODO: check if user_init is used, and only call that method in wrapper if so.
    // This is just a hack that forces user_init to be always present, even when unneded.
    asm.user_init();
    if entry_sig.inputs() == [Type::Int(Int::ISize), uint8_ptr_ptr]
        && entry_sig.output() == &Type::Int(Int::ISize)
    {
        let string = asm.alloc_type(Type::PlatformString);
        let sig = asm.sig(
            [Type::PlatformArray {
                elem: string,
                dims: NonZeroU8::new(1).unwrap(),
            }],
            Type::Void,
        );
        let tcctor = MethodRef::new(
            *asm.main_module(),
            asm.alloc_string(".tcctor"),
            asm.sig([], Type::Void),
            MethodKind::Static,
            vec![].into(),
        );
        let tcctor = asm.alloc_methodref(tcctor);
        let static_init = MethodRef::new(
            *asm.main_module(),
            asm.alloc_string("static_init"),
            asm.sig([], Type::Void),
            MethodKind::Static,
            vec![].into(),
        );

        let static_init = asm.alloc_methodref(static_init);
        let argv = asm.alloc_node(Const::ISize(0_i64));
        let argv = asm.alloc_node(CILNode::PtrCast(
            argv,
            Box::new(crate::cilnode::PtrCastRes::Ptr(uint8_ptr_idx)),
        ));
        let args = [asm.alloc_node(Const::ISize(0_i64)), argv];

        let call_main = CILNode::call(entrypoint, args);
        let call_main = asm.alloc_node(call_main);
        let blocks = vec![BasicBlock::new(
            vec![
                asm.alloc_root(CILRoot::call(tcctor, [])),
                asm.alloc_root(CILRoot::call(static_init, [])),
                asm.alloc_root(CILRoot::Pop(call_main)),
                asm.alloc_root(CILRoot::VoidRet),
            ],
            2,
            None,
        )];
        let mimpl = MethodImpl::MethodBody {
            blocks,
            locals: vec![],
        };
        let method = MethodDef::new(
            Access::Extern,
            main_module,
            entrypoint_name,
            sig,
            MethodKind::Static,
            mimpl,
            vec![Some(asm.alloc_string("args"))],
        );

        asm.new_method(method)
    } else if entry_sig.inputs().is_empty() && entry_sig.output() == &Type::Void {
        let sig = asm.sig([], Type::Void);
        let tcctor = MethodRef::new(
            *asm.main_module(),
            asm.alloc_string(".tcctor"),
            asm.sig([], Type::Void),
            MethodKind::Static,
            vec![].into(),
        );
        let tcctor = asm.alloc_methodref(tcctor);
        let static_init = MethodRef::new(
            *asm.main_module(),
            asm.alloc_string("static_init"),
            asm.sig([], Type::Void),
            MethodKind::Static,
            vec![].into(),
        );
        let static_init = asm.alloc_methodref(static_init);
        let blocks = vec![BasicBlock::new(
            vec![
                asm.alloc_root(CILRoot::call(tcctor, [])),
                asm.alloc_root(CILRoot::call(static_init, [])),
                asm.alloc_root(CILRoot::call(entrypoint, [])),
                //CILRoot::debug(&format!("Preparing to execute the main program.")).into(),
                asm.alloc_root(CILRoot::VoidRet),
            ],
            0,
            None,
        )];
        let method = MethodDef::new(
            Access::Extern,
            main_module,
            entrypoint_name,
            sig,
            MethodKind::Static,
            crate::MethodImpl::MethodBody {
                blocks,
                locals: vec![],
            },
            vec![],
        );

        asm.new_method(method)
    } else {
        panic!("Unsuported entrypoint wrapper signature! entrypoint:{entrypoint:?}");
    }
}

/// Creates the entry point of a program whose `main` goes through the standard library's `lang_start`: the
/// statics are initialised, `start(main, argc, argv, sigpipe)` runs, and the process exits with its result.
/// `start` is `lang_start` instantiated for the return type of `main`.
pub fn start_wrapper(
    start: MethodRef,
    main: MethodRef,
    sigpipe: u8,
    asm: &mut Assembly,
) -> MethodDefIdx {
    // An assembly compiled on its own is one object of the program: `main` runs every object's initialisers.
    let initialises = !asm.is_unit();
    let start_sig = asm[start.sig()].clone();
    let argv_tpe = start_sig.inputs()[2];
    let main_module = asm.main_module();
    let entrypoint_name = asm.alloc_string("entrypoint");
    let start = asm.alloc_methodref(start);
    let main = asm.alloc_methodref(main);
    if initialises {
        asm.user_init();
    }
    let void_fn = asm.sig([], Type::Void);
    let mut main_fn = |name: &str, sig, asm: &mut Assembly| {
        let mref = MethodRef::new(
            *main_module,
            asm.alloc_string(name),
            sig,
            MethodKind::Static,
            vec![].into(),
        );
        asm.alloc_methodref(mref)
    };
    let argc_sig = asm.sig([], Type::Int(Int::ISize));
    let argc = main_fn("rcl_argc", argc_sig, asm);
    let argv_sig = asm.sig([], argv_tpe);
    let argv = main_fn("rcl_argv", argv_sig, asm);
    let exit_sig = asm.sig([Type::Int(Int::I32)], Type::Void);
    let exit = main_fn("exit", exit_sig, asm);
    let args = [
        asm.alloc_node(CILNode::LdFtn(main)),
        asm.alloc_node(CILNode::call(argc, [])),
        asm.alloc_node(CILNode::call(argv, [])),
        asm.alloc_node(Const::U8(sigpipe)),
    ];
    let code = asm.alloc_node(CILNode::call(start, args));
    let code = asm.alloc_node(CILNode::IntCast {
        input: code,
        target: Int::I32,
        extend: crate::cilnode::ExtendKind::SignExtend,
    });
    let mut roots = vec![];
    if initialises {
        let tcctor = main_fn(".tcctor", void_fn, asm);
        let static_init = main_fn("static_init", void_fn, asm);
        roots.push(asm.alloc_root(CILRoot::call(tcctor, [])));
        roots.push(asm.alloc_root(CILRoot::call(static_init, [])));
    }
    roots.push(asm.alloc_root(CILRoot::call(exit, [code])));
    roots.push(asm.alloc_root(CILRoot::VoidRet));
    let blocks = vec![BasicBlock::new(roots, 0, None)];
    let sig = asm.sig([], Type::Void);
    let method = MethodDef::new(
        Access::Extern,
        main_module,
        entrypoint_name,
        sig,
        MethodKind::Static,
        MethodImpl::MethodBody {
            blocks,
            locals: vec![],
        },
        vec![],
    );
    asm.new_method(method)
}
