use crate::utilis::encode;

use super::super::{asm::MAIN_MODULE, method::LocalDef, Assembly, Float, Int, MethodRef, Type};

use fxhash::{FxHashMap, FxHashSet};

/// Foreign functions whose declaration a system header of the C header gives and whose prototype from a Rust
/// declaration does not agree with it: they are called under their own name, through the header's declaration.
const SYSTEM_DECLARED: &[&str] = &[
    "printf",
    "puts",
    "memcmp",
    "memcpy",
    "strlen",
    "rename",
    "realpath",
    "unsetenv",
    "setenv",
    "getenv",
    "syscall",
    "fcntl",
    "execvp",
    "pthread_getattr_np",
    "ioctl",
    "pthread_attr_destroy",
    "pthread_attr_init",
    "pthread_attr_getstack",
    "sched_getaffinity",
    "sigemptyset",
    "sigaction",
    "sigaltstack",
    "poll",
    "malloc",
    "realloc",
    "free",
];
/// The functions and macros the C header defines itself, read from its text: a `#define` names one, and so does
/// a parameter list outside of every body that a body follows.
static HEADER_DEFINED: std::sync::LazyLock<FxHashSet<&'static str>> = std::sync::LazyLock::new(|| {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names = FxHashSet::default();
    for header in [include_str!("c_header.h"), include_str!("c_int128.h")] {
        for line in header.lines() {
            if let Some(defined) = line.trim_start().strip_prefix("#define ") {
                let defined = defined.trim_start();
                let end = defined.find(|c| !is_ident(c)).unwrap_or(defined.len());
                names.insert(&defined[..end]);
            }
        }
        // The name before the last parameter list opened outside of every body, and where that list closed.
        let mut candidate: Option<(&'static str, usize)> = None;
        let (mut braces, mut parens) = (0_usize, 0_usize);
        // A preprocessor line, with the lines that continue it, defines no function by itself.
        let mut directive = header.trim_start().starts_with('#');
        for (at, c) in header.char_indices() {
            if c == '\n' {
                let continued = directive && header[..at].ends_with('\\');
                let next = header[at + 1..].trim_start_matches([' ', '\t']);
                directive = continued || next.starts_with('#');
            }
            if directive {
                continue;
            }
            match c {
                '(' => {
                    if braces == 0 && parens == 0 {
                        let before = header[..at].trim_end();
                        let start = before.rfind(|c| !is_ident(c)).map_or(0, |at| at + 1);
                        candidate = Some((&before[start..], 0));
                    }
                    parens += 1;
                }
                ')' => {
                    parens = parens.saturating_sub(1);
                    if braces == 0 && parens == 0 {
                        candidate = candidate.map(|(name, _)| (name, at + 1));
                    }
                }
                '{' => {
                    if braces == 0 {
                        if let Some((name, closed)) = candidate {
                            if closed != 0 && header[closed..at].trim().is_empty() && !name.is_empty() {
                                names.insert(name);
                            }
                        }
                    }
                    braces += 1;
                }
                '}' => braces = braces.saturating_sub(1),
                ';' if braces == 0 && parens == 0 => candidate = None,
                _ => {}
            }
        }
    }
    names
});
/// Whether a foreign function of this name is called under its own name, with no declaration from the program.
pub(crate) fn is_header_declared(name: &str) -> bool {
    // The header makes its vector functions with macros, one for each element type.
    SYSTEM_DECLARED.contains(&name) || HEADER_DEFINED.contains(name) || name.starts_with("rcl_simd_")
}
/// The foreign functions the program declares itself, each by its name and type. Their C names carry
/// `EXTERN_PREFIX`, so a prototype made from a Rust declaration never meets the one a system header gives the
/// same function. A name the program has more than once (declared with two types, or declared and also defined:
/// a crate with a `#[global_allocator]` defines `__rust_dealloc` and calls it as `alloc` declares it) stands
/// for one type alone in C, so each declaration of such a name gets a C name of its own, with a number after it.
///
/// They are those of the assembly the thread is exporting: each thread exports one at a time.
thread_local! {
    static DECLARED_EXTERNS: std::cell::RefCell<Option<FxHashMap<ExternKey, Option<u32>>>> =
        const { std::cell::RefCell::new(None) };
}
thread_local! {
    /// The statics of the exported assembly that are C data of another type than their own (`set_data_statics`).
    static DATA_STATICS: std::cell::RefCell<FxHashSet<super::super::Interned<super::super::IString>>> =
        std::cell::RefCell::new(FxHashSet::default());
}
/// Records which statics of the main module the exported program defines as data: C knows each as a structure
/// of bytes and addresses, so the code that names one reads it through a pointer to its own type.
pub(super) fn set_data_statics(asm: &Assembly, defines: impl Fn(&super::super::class::StaticFieldDef) -> bool) {
    let names = (asm.class_defs().values())
        .filter(|class| &asm[class.name()] == MAIN_MODULE)
        .flat_map(|main_module| main_module.static_fields())
        .filter(|field| field.data.is_some() && defines(field))
        .map(|field| field.name)
        .collect();
    DATA_STATICS.with(|statics| *statics.borrow_mut() = names);
}
/// Whether the static `field` is defined as data (`set_data_statics`).
pub(super) fn is_data_static(asm: &Assembly, field: &super::super::StaticFieldDesc) -> bool {
    &asm[asm[field.owner()].name()] == MAIN_MODULE
        && DATA_STATICS.with(|statics| statics.borrow().contains(&field.name()))
}
/// A string literal that holds `bytes`: an array of bytes can start with it, and the rest of the array is zero.
pub(super) fn byte_literal(bytes: &[u8]) -> String {
    let mut literal = String::with_capacity(bytes.len() + 2);
    literal.push('"');
    for byte in bytes {
        match byte {
            // A question mark can start a trigraph, and the rest are the literal's own.
            b' '..=b'~' if !matches!(byte, b'"' | b'\\' | b'?') => literal.push(*byte as char),
            _ => literal.push_str(&format!("\\{byte:03o}")),
        }
    }
    literal.push('"');
    literal
}
type ExternKey = (
    super::super::Interned<super::super::IString>,
    super::super::Interned<super::super::FnSig>,
);
pub(super) const EXTERN_PREFIX: &str = "rcl_ext_";
/// Records which foreign functions the exported program declares itself.
pub(super) fn set_declared_externs(asm: &Assembly) {
    let mut uses: FxHashMap<_, u32> = FxHashMap::default();
    for def in asm.method_defs().values() {
        *uses.entry((def.class(), def.name())).or_default() += 1;
    }
    let externs = asm
        .method_defs()
        .values()
        .filter(|def| def.resolved_implementation(asm).is_extern())
        .filter(|def| !is_header_declared(&asm[def.name()]))
        .map(|def| {
            let shared = uses[&(def.class(), def.name())] > 1;
            let number = shared.then(|| def.sig().inner());
            ((def.name(), def.sig()), number)
        })
        .collect();
    DECLARED_EXTERNS.with(|declared| *declared.borrow_mut() = Some(externs));
}
/// The C name of a foreign function the program declares itself, and nothing for any other function.
fn declared_extern_name(mref: &MethodRef, mname: &str) -> Option<String> {
    let number = DECLARED_EXTERNS
        .with(|declared| declared.borrow().as_ref()?.get(&(mref.name(), mref.sig())).copied())?;
    Some(match number {
        Some(number) => format!("{EXTERN_PREFIX}{mname}_{number}"),
        None => format!("{EXTERN_PREFIX}{mname}"),
    })
}
/// The functions a function body may call under their own name: every word the C header follows with an open
/// parenthesis, which holds the functions it defines, the ones its macros call and the ones it calls itself.
static HEADER_CALLED: std::sync::LazyLock<FxHashSet<&'static str>> = std::sync::LazyLock::new(|| {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut names = FxHashSet::default();
    for header in [include_str!("c_header.h"), include_str!("c_int128.h")] {
        for (at, _) in header.match_indices('(') {
            let before = &header[..at];
            let start = before.rfind(|c| !is_ident(c)).map_or(0, |at| at + 1);
            if start < at {
                names.insert(&before[start..]);
            }
        }
    }
    names
});
/// The C name of a variable of a function: a local or an argument. A variable named as a function its body may
/// call (`abort`, `free`, `poll`) would hide that function from the body, so it gets a name no function has.
pub(super) fn variable_name(name: &str) -> String {
    let ident = escape_nonfn_name(name);
    let hides = SYSTEM_DECLARED.contains(&ident.as_str())
        || HEADER_DEFINED.contains(ident.as_str())
        || HEADER_CALLED.contains(ident.as_str())
        || matches!(ident.as_str(), "socket" | "errno" | "stdin" | "stdout");
    if hides {
        format!("i{}", encode(crate::calculate_hash(&ident)))
    } else {
        ident
    }
}
/// The C name of the parameter an argument of a function comes in.
pub(super) fn arg_param(inputs: &[ArgDef], asm: &Assembly, arg: u32) -> String {
    let (tpe, name) = inputs[arg as usize];
    match name {
        // The parameter of an argument that comes by its address holds that address, and has no name of Rust's.
        _ if asm.passed_by_address(tpe).is_some() => format!("rcl_arg{arg}"),
        Some(name) => variable_name(&asm[name]),
        None => format!("A{arg}"),
    }
}
/// The place an argument of a function is in: its parameter, and for an argument that came by its address the
/// aligned copy `RCL_ARG_BY_ADDRESS` made of it.
pub(super) fn arg_place(inputs: &[ArgDef], asm: &Assembly, arg: u32) -> String {
    if asm.passed_by_address(inputs[arg as usize].0).is_some() {
        format!("(*rcl_at{arg})")
    } else {
        arg_param(inputs, asm, arg)
    }
}
/// An argument of a function: its type and its name.
type ArgDef = (Type, Option<super::super::Interned<super::super::IString>>);
/// The C type of a parameter of a function: the type of its value, or an address for a value more aligned than
/// the stack.
pub(super) fn param_c_type(tpe: Type, asm: &Assembly) -> String {
    if asm.passed_by_address(tpe).is_some() {
        "void*".into()
    } else {
        nonvoid_c_type(tpe, asm)
    }
}
/// Finds the name of this local
pub(super) fn local_name(locals: &[LocalDef], asm: &Assembly, loc: u32) -> String {
    // If the name of this local repeats, use the L form.
    if locals
        .iter()
        .filter(|(name, _)| *name == locals[loc as usize].0)
        .count()
        > 1
    {
        return format!("L{loc}");
    }
    match locals[loc as usize].0 {
        Some(local_name) => variable_name(&asm[local_name]),
        None => format!("L{loc}"),
    }
}

/// The longest name `shortened` leaves as it is.
const LONG_IDENT: usize = 40;
/// A name of a type, which is the path of a Rust type with all its arguments and is often hundreds of characters
/// long, cut to its start and a hash of the whole. Such names were most of the bytes of a C file; no other file
/// has to agree on them, since no symbol carries one.
pub(super) fn shortened(ident: String) -> String {
    if ident.len() <= LONG_IDENT {
        return ident;
    }
    let start: String = ident.chars().take(LONG_IDENT / 2).collect();
    format!("{start}_{}", encode(crate::calculate_hash(&ident)))
}
/// The C name of the class named `name`.
pub(super) fn class_ident(name: &str) -> String {
    shortened(escape_nonfn_name(name))
}
/// What `escape_ident` writes in place of a character a C identifier cannot hold.
fn ident_escape(c: char) -> Option<&'static str> {
    Some(match c {
        '.' | ' ' => "_",
        '~' => "_tilda_",
        '=' => "_eq_",
        '#' => "_pound_",
        ':' => "_col_",
        '[' => "_srpar_",
        ']' => "_slpar_",
        '(' => "_rpar_",
        ')' => "_lpar_",
        '{' => "_rbra_",
        '}' => "_lbra_",
        '$' if *super::ASCII_IDENTS => "_dsig_",
        _ => return None,
    })
}
/// Escapes a given identifier. Every name the exporter writes goes through here, most of them with nothing to
/// escape, so the identifier is written in one pass.
pub(super) fn escape_ident(ident: &str) -> String {
    let mut escaped = if ident.chars().any(|c| ident_escape(c).is_some()) {
        let mut escaped = String::with_capacity(ident.len() + 16);
        for c in ident.chars() {
            match ident_escape(c) {
                Some(word) => escaped.push_str(word),
                None => escaped.push(c),
            }
        }
        escaped
    } else {
        ident.to_owned()
    };
    if escaped.chars().next().unwrap().is_numeric() {
        escaped = format!("p{escaped}");
    }
    // Check if reserved.
    match escaped.as_str() {
        "int" | "default" | "float" | "double" | "long" | "short" | "register" | "stderr"
        | "environ" | "struct" | "union" | "linux" | "inline" | "asm" | "signed" | "unsigned"
        | "bool" | "char" | "case" | "switch" | "volatile" | "auto" | "void" | "unix"
        // The other words of C a Rust name can be, as it is or written `r#`.
        | "goto" | "sizeof" | "typedef" | "restrict" | "typeof" | "const" | "static" | "extern"
        | "if" | "else" | "for" | "while" | "do" | "return" | "break" | "continue" | "enum"
        | "alignof" | "alignas" => {
            format!("i{}", encode(crate::calculate_hash(&escaped)))
        }
        _ => escaped,
    }
}
/// Returns a string representing this type, with special handling for `void`.
/// In other cases, this is equivalent to [`c_tpe`].
pub(super) fn nonvoid_c_type(field_tpe: Type, asm: &Assembly) -> String {
    match field_tpe {
        Type::Void => "RustVoid".into(),
        _ => c_tpe(field_tpe, asm),
    }
}
/// Returns a string repesenting this type in C.
pub(super) fn c_tpe(field_tpe: Type, asm: &Assembly) -> String {
    match field_tpe {
        Type::Ptr(type_idx) | Type::Ref(type_idx) => format!("{}*", c_tpe(asm[type_idx], asm)),
        Type::Int(int) => match int {
            Int::U8 => "uint8_t".into(),
            Int::U16 => "uint16_t".into(),
            Int::U32 => "uint32_t".into(),
            Int::U64 => "uint64_t".into(),
            Int::U128 => "rcl_u128".into(),
            Int::USize => "uintptr_t".into(),
            Int::I8 => "int8_t".into(),
            Int::I16 => "int16_t".into(),
            Int::I32 => "int32_t".into(),
            Int::I64 => "int64_t".into(),
            Int::I128 => "rcl_i128".into(),
            Int::ISize => "intptr_t".into(),
        },
        Type::ClassRef(class_ref_idx) => {
            if asm.class_ref_to_def(class_ref_idx).is_some_and(|def| {
                asm[def].has_nonveralpping_layout() && asm[def].explict_size().is_some()
            }) {
                format!("struct {}", class_ident(&asm[asm[class_ref_idx].name()]))
            } else {
                format!("union {}", class_ident(&asm[asm[class_ref_idx].name()]))
            }
        }
        Type::Float(float) => match float {
            Float::F16 => "_Float16".into(),
            Float::F32 => "float".into(),
            Float::F64 => "double".into(),
            Float::F128 => "_Float128".into(),
        },
        Type::PlatformString => "char*".into(),
        Type::PlatformChar => "char".into(),
        Type::PlatformGeneric(_, generic_kind) => todo!(),
        Type::PlatformObject => "void*".into(),
        Type::Bool => "bool".into(),
        Type::Void => "void".into(),
        Type::PlatformArray { elem, dims } => format!(
            "{elem}{dims}",
            elem = c_tpe(asm[elem], asm),
            dims = "*".repeat(dims.get() as usize)
        ),
        Type::FnPtr(_) => "void*".into(),
        Type::SIMDVector(vec) => {
            format!(
                "__simdvec{elem}_{count}",
                elem = std::convert::Into::<Type>::into(vec.elem()).mangle(asm),
                count = vec.count()
            )
        }
    }
}
/// The longest Rust symbol that is its own C name.
const LONG_SYMBOL: usize = 24;
/// The C name of a function of Rust's, whose symbol is hundreds of characters long with its generic arguments: a
/// hash of the symbol. A C file names a function at each call, and an object file names every function that is
/// its own (a `static` one), which no other file ever asks for by name: the symbols were most of the bytes of
/// both. A function other files know is declared under its symbol (`__asm__`), so only C sees the short name.
fn short_symbol(name: String) -> String {
    if name.len() > LONG_SYMBOL && name.starts_with("_R") {
        format!("r{}", encode(crate::calculate_hash(&name)))
    } else {
        name
    }
}
/// Gets the name of a given method, wiht special handling for intriniscs.
pub(super) fn mref_to_name(mref: &MethodRef, asm: &Assembly) -> String {
    let class = &asm[mref.class()];
    let class_name = escape_nonfn_name(&asm[class.name()]);
    let mname = short_symbol(escape_ident(&asm[mref.name()]));
    // The builtins made for each type they are asked for: one name stands for one of them in C.
    let per_type = matches!(
        mname.as_str(),
        "transmute" | "create_slice" | "store_fat_ptr" | "uninit_val" | "unaligned_read" | "ovf_check_tuple"
    );
    if class.asm().is_some()
        || matches!(mref.output(asm), Type::SIMDVector(_))
        || mref
            .stack_inputs(asm)
            .iter()
            .any(|tpe| matches!(tpe, Type::SIMDVector(_)))
        || mname.starts_with("simd_")
        || per_type
        || mname == "_Unwind_Backtrace"
    {
        let mangled = escape_ident(
            &asm[mref.sig()]
                .iter_types()
                .map(|tpe| tpe.mangle(asm))
                .collect::<String>(),
        );
        // The C header defines some of the others, under their whole names.
        let mangled = if per_type { shortened(mangled) } else { mangled };

        let stem = class_member_name(&class_name, &mname);
        format!("{stem}{mangled}")
    } else if let Some(name) = declared_extern_name(mref, &mname).filter(|_| class_name == MAIN_MODULE) {
        name
    } else {
        class_member_name(&class_name, &mname)
    }
}
/// Gets the name of a member of a given class.
pub(super) fn class_member_name(class_name: &str, method_name: &str) -> String {
    if class_name == MAIN_MODULE {
        method_name.into()
    } else {
        format!("{class_name}_{method_name}")
    }
}
pub(super) fn escape_nonfn_name(name: &str) -> String {
    let res = escape_ident(name);
    match res.as_ref() {
        "sigaction" => "sigactn".to_owned(),
        "sigaltstack" => "sigaltstck".to_owned(),
        _ => res,
    }
}
