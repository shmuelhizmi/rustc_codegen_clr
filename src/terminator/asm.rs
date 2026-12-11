//! Inline assembly. The few instructions programs reach on every path are answered in C, so that any C compiler
//! takes them. The instructions that ask the processor what it can do, `cpuid` and `xgetbv`, are functions of the
//! C header, which run them and leave out of the answer what the header has no C for: a crate that asks before it
//! uses vector instructions then takes code this backend can run. `lock not` on a word in memory, which crates run
//! as a cheap full memory barrier, is a function of the C header too, and so is `syscall`, which goes through the
//! C library's function of that name. Assembly with no instruction at all, which crates write to keep a value
//! from the optimiser, only hands each value it takes to where it gives it back. Any other x86 assembly becomes a
//! C function of its own whose body is the assembly as GNU C writes it (`gnu_asm`); a C compiler with no assembler
//! for it ends the program where the function is called, and so does assembly this cannot write.
use crate::assembly::MethodCompileCtx;
use cilly::{
    cil_node::V1Node, cil_root::V1Root, cil_tree::CILTree, cilnode::MethodKind, Const, Int, MethodRef, Type,
};
use rustc_ast::{InlineAsmOptions, InlineAsmTemplatePiece};
use rustc_codegen_clr_place::{place_address, place_set};
use rustc_codegen_clr_type::GetTypeExt;
use rustc_codgen_clr_operand::{handle_operand, operand_address};
use rustc_middle::mir::{BasicBlock, InlineAsmOperand};

pub fn inline_asm<'tcx>(
    (template, options): (&[InlineAsmTemplatePiece], InlineAsmOptions),
    operands: &[InlineAsmOperand<'tcx>],
    targets: &[BasicBlock],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Vec<CILTree> {
    let text: String = template
        .iter()
        .map(|piece| match piece {
            InlineAsmTemplatePiece::String(text) => text.as_ref(),
            InlineAsmTemplatePiece::Placeholder { .. } => " ",
        })
        .collect();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut trees: Vec<CILTree> = Vec::new();
    if without_comments(&text).trim().is_empty() {
        if let Some(moves) = pass_through(operands, ctx) {
            trees.extend(moves.into_iter().map(CILTree::from));
            trees.push(continue_at(targets, ctx));
            return trees;
        }
    }
    if let Some(flip) = lock_not(&words, operands, ctx) {
        trees.push(flip.into());
        trees.push(continue_at(targets, ctx));
        return trees;
    }
    if let Some(call) = syscall(&words, operands, ctx) {
        trees.extend(call.into_iter().map(CILTree::from));
        trees.push(continue_at(targets, ctx));
        return trees;
    }
    if let Some(call) = query(&words, operands, ctx) {
        trees.push(call.into());
        trees.push(continue_at(targets, ctx));
        return trees;
    }
    let Some(call) = gnu_asm((template, options), operands, ctx) else {
        let message = format!("Assembly the backend cannot write in C: {}", text.trim());
        eprintln!("{message}");
        return vec![V1Root::throw(&message, ctx).into()];
    };
    trees.push(call.into());
    trees.push(continue_at(targets, ctx));
    trees
}
/// The assembly's text without its comments: `/* */`, and `//`, `#` or `;` to the end of a line.
fn without_comments(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start + 2..].split_once("*/").map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    kept.lines()
        .map(|line| line.split(['#', ';']).next().unwrap_or(""))
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}
/// What assembly with no instruction does: a register that is both read and written keeps its value, so the
/// value goes to where the register is stored afterwards. None when an operand is of another kind.
fn pass_through<'tcx>(
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<Vec<V1Root>> {
    let mut moves = Vec::new();
    for operand in operands {
        match operand {
            InlineAsmOperand::In { .. } | InlineAsmOperand::Const { .. } => {}
            InlineAsmOperand::InOut {
                in_value,
                out_place,
                ..
            } => {
                let value = handle_operand(in_value, ctx);
                if let Some(place) = out_place {
                    moves.push(place_set(place, value, ctx));
                }
            }
            _ => return None,
        }
    }
    Some(moves)
}
/// The jump to where the code after the assembly is. Assembly that says it does not return has no such place:
/// the program ends if it returns all the same.
fn continue_at(targets: &[BasicBlock], ctx: &mut MethodCompileCtx<'_, '_>) -> CILTree {
    match targets.first() {
        Some(target) => V1Root::GoTo {
            target: target.as_u32(),
            sub_target: 0,
        }
        .into(),
        None => V1Root::throw("Inline assembly that does not return returned!", ctx).into(),
    }
}
/// `lock not dword ptr [{0}]` and `lock not qword ptr [{0}]`: the call of the header function that flips the word
/// the one register operand points at.
fn lock_not<'tcx>(
    words: &[&str],
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<V1Root> {
    let name = match words {
        ["lock", "not", "dword", "ptr"] => "rcl_asm_lock_not_u32",
        ["lock", "not", "qword", "ptr"] => "rcl_asm_lock_not_u64",
        _ => return None,
    };
    let [InlineAsmOperand::In { value, .. }] = operands else {
        return None;
    };
    let void_ptr = ctx.nptr(Type::Void);
    let at = handle_operand(value, ctx).cast_ptr(void_ptr);
    let main = *ctx.main_module();
    let flip = MethodRef::new(
        main,
        ctx.alloc_string(name),
        ctx.sig([void_ptr], Type::Void),
        MethodKind::Static,
        vec![].into(),
    );
    Some(V1Root::Call {
        site: ctx.alloc_methodref(flip),
        args: [at].into(),
    })
}
/// `cpuid`, alone or between the two instructions that keep `rbx` for the compiler, and `xgetbv`: the call of the
/// header function that runs it. It gets the values of the registers the instruction reads, zero for one the
/// assembly does not fill, and the places of the registers it writes, null for one nobody reads. The one operand
/// that is in no register of its own is the one `rbx` is moved to. None for assembly of another shape.
fn query<'tcx>(
    words: &[&str],
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<V1Root> {
    // The registers read and the registers written, in the order of the header function's parameters.
    let (name, read, written): (_, &[&str], &[&str]) = match words {
        ["cpuid"] | ["mov", "rbx", "cpuid", "xchg", "rbx"] => ("rcl_asm_cpuid", &["ax", "cx"], &["ax", "bx", "cx", "dx"]),
        ["xgetbv"] => ("rcl_asm_xgetbv", &["cx"], &["ax", "dx"]),
        _ => return None,
    };
    let void_ptr = ctx.nptr(Type::Void);
    let mut values: Vec<Option<V1Node>> = vec![None; read.len()];
    let mut places: Vec<Option<V1Node>> = vec![None; written.len()];
    for operand in operands {
        let (reg, value, place) = match operand {
            InlineAsmOperand::In { reg, value } => (*reg, Some(value), None),
            InlineAsmOperand::InOut { reg, in_value, out_place, .. } => (*reg, Some(in_value), *out_place),
            InlineAsmOperand::Out { reg, place, .. } => (*reg, None, *place),
            _ => return None,
        };
        let register = register(reg).unwrap_or_else(|| "bx".into());
        if let Some(value) = value {
            let slot = read.iter().position(|read| *read == register.as_str())?;
            values[slot] = Some(cilly::conv_u32!(handle_operand(value, ctx)));
        }
        if let Some(place) = place {
            let slot = written.iter().position(|written| *written == register.as_str())?;
            let ty = ctx.monomorphize(place.ty(ctx.body(), ctx.tcx()).ty);
            if ctx.layout_of(ty).size.bytes() != 4 {
                return None;
            }
            places[slot] = Some(place_address(&place, ctx).cast_ptr(void_ptr));
        }
    }
    let u32_tpe = Type::Int(Int::U32);
    let inputs: Vec<Type> = (read.iter().map(|_| u32_tpe)).chain(written.iter().map(|_| void_ptr)).collect();
    let main = *ctx.main_module();
    let function = MethodRef::new(main, ctx.alloc_string(name), ctx.sig(inputs, Type::Void), MethodKind::Static, vec![].into());
    let mut args: Vec<V1Node> = Vec::new();
    for value in values {
        args.push(value.unwrap_or_else(|| V1Node::V2(ctx.alloc_node(Const::U32(0)))));
    }
    for place in places {
        args.push(place.unwrap_or_else(|| V1Node::V2(ctx.alloc_node(Const::USize(0))).cast_ptr(void_ptr)));
    }
    Some(V1Root::Call { site: ctx.alloc_methodref(function), args: args.into() })
}
/// The registers a system call takes its number and its six arguments in, in the order of the header function.
const SYSCALL_INPUTS: [&str; 7] = ["ax", "di", "si", "dx", "r10", "r8", "r9"];
/// The name of the register an operand is bound to, when it is bound to one.
fn register(reg: rustc_target::asm::InlineAsmRegOrRegClass) -> Option<String> {
    match reg {
        rustc_target::asm::InlineAsmRegOrRegClass::Reg(reg) => Some(reg.name().into_owned()),
        rustc_target::asm::InlineAsmRegOrRegClass::RegClass(_) => None,
    }
}
/// `syscall`, alone or followed by `ud2` where it does not return: the call of the header function with the
/// number and the arguments the registers hold, and its answer stored where `rax` goes. A register the assembly
/// does not fill is passed as zero.
fn syscall<'tcx>(
    words: &[&str],
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<Vec<V1Root>> {
    if !matches!(words, ["syscall"] | ["syscall", "ud2"]) {
        return None;
    }
    let mut inputs: [Option<V1Node>; 7] = Default::default();
    let mut answer = None;
    for operand in operands {
        let (reg, value, place) = match operand {
            InlineAsmOperand::In { reg, value } => (*reg, Some(value), None),
            InlineAsmOperand::InOut {
                reg,
                in_value,
                out_place,
                ..
            } => (*reg, Some(in_value), *out_place),
            InlineAsmOperand::Out { reg, place, .. } => (*reg, None, *place),
            _ => return None,
        };
        let name = register(reg)?;
        if let Some(value) = value {
            let slot = SYSCALL_INPUTS.iter().position(|input| *input == name.as_str())?;
            inputs[slot] = Some(cilly::conv_usize!(handle_operand(value, ctx)));
        }
        if let Some(place) = place {
            // The kernel answers in `rax`, and writes over `rcx` and `r11`, which no code reads afterwards.
            if name != "ax" {
                return None;
            }
            answer = Some(place);
        }
    }
    let usize_tpe = Type::Int(Int::USize);
    let main = *ctx.main_module();
    let function = MethodRef::new(
        main,
        ctx.alloc_string("rcl_asm_syscall"),
        ctx.sig([usize_tpe; 7], usize_tpe),
        MethodKind::Static,
        vec![].into(),
    );
    let function = ctx.alloc_methodref(function);
    let args: Vec<V1Node> = inputs
        .into_iter()
        .map(|input| input.unwrap_or_else(|| V1Node::V2(ctx.alloc_node(Const::USize(0)))))
        .collect();
    let call = cilly::call!(function, args);
    let Some(place) = answer else {
        return Some(vec![V1Root::Pop { tree: call }]);
    };
    let ty = ctx.monomorphize(place.ty(ctx.body(), ctx.tcx()).ty);
    if ctx.layout_of(ty).size.bytes() != 8 {
        return None;
    }
    let address = place_address(&place, ctx).cast_ptr(ctx.nptr(Type::Int(Int::ISize)));
    Some(vec![V1Root::STIndISize(address, cilly::conv_isize!(call))])
}

/// Where assembly wants a value: any register of a class, or one register. `constraint` is GNU C's letter for
/// the class, `fixed` the register's name there, and `vector` says the register holds floats and vectors. `whole`
/// is the letter that prints a vector register at the width the class has: an `xmm`, a `ymm` or a `zmm`.
struct Seat {
    constraint: &'static str,
    fixed: Option<String>,
    vector: bool,
    whole: &'static str,
}
impl Seat {
    fn of(reg: rustc_target::asm::InlineAsmRegOrRegClass) -> Option<Self> {
        use rustc_target::asm::{InlineAsmReg, InlineAsmRegClass, InlineAsmRegOrRegClass, X86InlineAsmRegClass};
        match reg {
            InlineAsmRegOrRegClass::RegClass(InlineAsmRegClass::X86(class)) => {
                // A wider vector register is asked for as its low sixteen bytes, which is all the C compiler is
                // told this program uses, and printed whole: the assembly can fill the rest, and no value of
                // more than sixteen bytes goes in or out.
                let (constraint, vector, whole) = match class {
                    X86InlineAsmRegClass::reg => ("r", false, "x"),
                    X86InlineAsmRegClass::reg_abcd => ("Q", false, "x"),
                    X86InlineAsmRegClass::reg_byte => ("q", false, "x"),
                    X86InlineAsmRegClass::xmm_reg => ("x", true, "x"),
                    X86InlineAsmRegClass::ymm_reg => ("x", true, "t"),
                    X86InlineAsmRegClass::zmm_reg => ("x", true, "g"),
                    _ => return None,
                };
                Some(Self { constraint, fixed: None, vector, whole })
            }
            InlineAsmRegOrRegClass::Reg(InlineAsmReg::X86(reg)) => {
                let name = reg.name();
                let (constraint, fixed, vector) = match name {
                    "ax" | "bx" | "cx" | "dx" | "si" | "di" => ("r", format!("r{name}"), false),
                    "al" | "bl" | "cl" | "dl" | "sil" | "dil" => ("q", name.to_owned(), false),
                    _ if name.starts_with('r') && name[1..].parse::<u8>().is_ok() => ("r", name.to_owned(), false),
                    _ if sixteen(name, "xmm").is_some() => ("x", name.to_owned(), true),
                    _ => return None,
                };
                Some(Self { constraint, fixed: Some(fixed), vector, whole: "x" })
            }
            _ => None,
        }
    }
    /// The C type of the variable that holds a value of `size` bytes in this seat.
    fn holds(&self, size: u64) -> Option<&'static str> {
        Some(match (self.vector, size) {
            (false, 1) => "uint8_t",
            (false, 2) => "uint16_t",
            (false, 4) => "uint32_t",
            (false, 8) => "uint64_t",
            (true, 4) => "float",
            (true, 8) => "double",
            (true, 16) => "rcl_asm_v16",
            _ => return None,
        })
    }
    /// The letter GNU C puts before an operand to print the register at the width a placeholder asks for.
    fn width(&self, modifier: Option<char>) -> Option<&'static str> {
        Some(match (self.vector, self.constraint, modifier) {
            (true, _, None) => self.whole,
            (true, _, Some('x')) => "x",
            (true, _, Some('y')) => "t",
            (true, _, Some('z')) => "g",
            (false, "q", None) | (false, _, Some('l')) => "b",
            (false, _, Some('h')) => "h",
            (false, _, Some('x')) => "w",
            (false, _, Some('e')) => "k",
            (false, _, None | Some('r')) => "q",
            _ => return None,
        })
    }
}
/// The number of the register `name` when it is one of the first sixteen of `family`.
fn sixteen(name: &str, family: &str) -> Option<u8> {
    name.strip_prefix(family)?.parse().ok().filter(|number| *number < 16)
}
/// The name GNU C knows a register by when assembly only overwrites it. `Some(None)` is a register no code the C
/// compiler writes holds a value in, which it need not be told about.
fn clobbered(reg: rustc_target::asm::InlineAsmRegOrRegClass) -> Option<Option<String>> {
    let rustc_target::asm::InlineAsmRegOrRegClass::Reg(rustc_target::asm::InlineAsmReg::X86(reg)) = reg else {
        return None;
    };
    let name = reg.name();
    if let Some(number) = ["xmm", "ymm", "zmm"].iter().find_map(|family| sixteen(name, family)) {
        return Some(Some(format!("xmm{number}")));
    }
    if ["zmm", "ymm", "k", "mm", "st", "tmm"].iter().any(|family| name.starts_with(family)) {
        return Some(None);
    }
    Seat::of(rustc_target::asm::InlineAsmRegOrRegClass::Reg(rustc_target::asm::InlineAsmReg::X86(reg)))
        .map(|seat| seat.fixed)
}
/// A reference to a numbered label, `2f` or `2b`, is one word to the GNU assembler. A macro that makes it of
/// tokens writes `2 f`, which the compiler's own assembler also takes: the two are put together again.
fn joined_labels(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let (before, number_on) = rest.split_at(at);
        let digits = number_on.len() - number_on.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, after) = number_on.split_at(digits);
        let spaces = after.len() - after.trim_start_matches(' ').len();
        let mut tail = after[spaces..].chars();
        let direction = tail.next().filter(|c| matches!(c, 'f' | 'b'));
        let ends = tail.next().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        let starts = before.chars().next_back().is_none_or(|c| c.is_ascii_whitespace() || c == ',');
        out.push_str(before);
        out.push_str(number);
        rest = match direction {
            Some(direction) if spaces > 0 && ends && starts => {
                out.push(direction);
                &after[spaces + 1..]
            }
            _ => after,
        };
    }
    out.push_str(rest);
    out
}
/// A piece of an assembly template as a C string that is a GNU C template holds it.
fn template_text(text: &str) -> String {
    let text = &joined_labels(text);
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '%' => out.push_str("%%"),
            '{' | '}' | '|' => {
                out.push('%');
                out.push(c);
            }
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}
/// The C of one assembly block: what it declares, what it gives the assembler and what it stores afterwards.
#[derive(Default)]
struct Written {
    params: Vec<Type>,
    args: Vec<V1Node>,
    before: String,
    seated: String,
    outputs: Vec<String>,
    inputs: Vec<String>,
    clobbers: Vec<String>,
    unseated: String,
    after: String,
}
impl Written {
    /// A value handed to the function: where it is, as C says it, and its size. A pointer comes as a pointer to
    /// nothing and a vector by its address, so that the function names no type of the program and can be
    /// compiled apart from it. None for a value of a type no register holds.
    fn value<'tcx>(
        &mut self,
        value: &rustc_middle::mir::Operand<'tcx>,
        ctx: &mut MethodCompileCtx<'tcx, '_>,
    ) -> Option<(String, u64)> {
        let ty = ctx.monomorphize(value.ty(ctx.body(), ctx.tcx()));
        let size = ctx.layout_of(ty).size.bytes();
        let tpe = ctx.type_from_cache(ty);
        let param = format!("A{}", self.params.len());
        let void_ptr = ctx.nptr(Type::Void);
        match tpe {
            Type::SIMDVector(_) => {
                self.params.push(void_ptr);
                self.args.push(operand_address(value, ctx).cast_ptr(void_ptr));
                return Some((param, size));
            }
            Type::Ptr(_) | Type::Ref(_) | Type::FnPtr(_) => {
                self.params.push(void_ptr);
                self.args.push(handle_operand(value, ctx).cast_ptr(void_ptr));
            }
            Type::Int(_) | Type::Float(_) => {
                self.params.push(tpe);
                self.args.push(handle_operand(value, ctx));
            }
            _ => return None,
        }
        Some((format!("&{param}"), size))
    }
    /// The place a result is stored in: the name of the parameter that holds its address.
    fn place<'tcx>(&mut self, place: &rustc_middle::mir::Place<'tcx>, ctx: &mut MethodCompileCtx<'tcx, '_>) -> (String, u64) {
        let ty = ctx.monomorphize(place.ty(ctx.body(), ctx.tcx()).ty);
        let size = ctx.layout_of(ty).size.bytes();
        let void_ptr = ctx.nptr(Type::Void);
        let param = format!("A{}", self.params.len());
        self.params.push(void_ptr);
        self.args.push(place_address(place, ctx).cast_ptr(void_ptr));
        (param, size)
    }
    /// One operand that sits in a register: `from` is where its first value is and `to` where its last goes, each
    /// with its size. The value is kept in a plain variable, and is in the register only around the assembly,
    /// where no call can overwrite a register that was asked for by name.
    fn seat(&mut self, idx: usize, seat: &Seat, (from, to): (Option<(String, u64)>, Option<(String, u64)>), early: bool) -> Option<()> {
        let size = from.iter().chain(&to).map(|(_, size)| *size).max()?;
        let tpe = seat.holds(size)?;
        self.before.push_str(&format!("{tpe} t{idx}; memset(&t{idx}, 0, sizeof(t{idx}));\n"));
        if let Some((from, size)) = &from {
            self.before.push_str(&format!("memcpy(&t{idx}, {from}, {size});\n"));
        }
        match &seat.fixed {
            Some(register) => self.seated.push_str(&format!("register {tpe} v{idx} __asm__(\"{register}\") = t{idx};\n")),
            None => self.seated.push_str(&format!("{tpe} v{idx} = t{idx};\n")),
        }
        let constraint = seat.constraint;
        match (&from, &to) {
            (Some(_), None) => self.inputs.push(format!("[v{idx}] \"{constraint}\" (v{idx})")),
            (Some(_), Some(_)) => self.outputs.push(format!("[v{idx}] \"+{constraint}\" (v{idx})")),
            (None, _) => {
                let early = if early && seat.fixed.is_none() { "&" } else { "" };
                self.outputs.push(format!("[v{idx}] \"={early}{constraint}\" (v{idx})"));
            }
        }
        if let Some((to, size)) = &to {
            self.unseated.push_str(&format!("t{idx} = v{idx};\n"));
            self.after.push_str(&format!("memcpy({to}, &t{idx}, {size});\n"));
        }
        Some(())
    }
}
/// x86 assembly as a call of a C function made for it. None for assembly this does not know how to write: a
/// label, a symbol, a register GNU C has no way to ask for, or a value that does not fit the register it is
/// given.
fn gnu_asm<'tcx>(
    (template, options): (&[InlineAsmTemplatePiece], InlineAsmOptions),
    operands: &[InlineAsmOperand<'tcx>],
    ctx: &mut MethodCompileCtx<'tcx, '_>,
) -> Option<V1Root> {
    let mut written = Written::default();
    // What a placeholder that names the operand is replaced with: a register and its seat, or a constant's text.
    let mut named: Vec<Option<Result<Seat, String>>> = Vec::new();
    for (idx, operand) in operands.iter().enumerate() {
        named.push(match operand {
            InlineAsmOperand::In { reg, value } => {
                let seat = Seat::of(*reg)?;
                let from = written.value(value, ctx)?;
                written.seat(idx, &seat, (Some(from), None), false)?;
                Some(Ok(seat))
            }
            InlineAsmOperand::Out { reg, place: None, .. } => match clobbered(*reg) {
                Some(clobber) => {
                    written.clobbers.extend(clobber.map(|name| format!("\"{name}\"")));
                    None
                }
                // A register of a class that is only overwritten: a variable nobody reads sits in it.
                None => {
                    let seat = Seat::of(*reg)?;
                    let tpe = seat.holds(if seat.vector { 16 } else { 8 })?;
                    written.seated.push_str(&format!("{tpe} v{idx};\n"));
                    written.outputs.push(format!("[v{idx}] \"=&{}\" (v{idx})", seat.constraint));
                    Some(Ok(seat))
                }
            },
            InlineAsmOperand::Out { reg, late, place: Some(place) } => {
                let seat = Seat::of(*reg)?;
                let to = written.place(place, ctx);
                written.seat(idx, &seat, (None, Some(to)), !late)?;
                Some(Ok(seat))
            }
            InlineAsmOperand::InOut { reg, in_value, out_place, .. } => {
                let seat = Seat::of(*reg)?;
                let from = written.value(in_value, ctx)?;
                // A register that is read and then only overwritten is still written to.
                let to = match out_place {
                    Some(place) => written.place(place, ctx),
                    None => (format!("&t{idx}"), 0),
                };
                written.seat(idx, &seat, (Some(from), Some(to)), false)?;
                Some(Ok(seat))
            }
            InlineAsmOperand::Const { value } => {
                let constant = ctx.monomorphize(value.const_);
                let ty = constant.ty();
                let evaluated = constant
                    .eval(ctx.tcx(), rustc_middle::ty::TypingEnv::fully_monomorphized(), value.span)
                    .ok()?;
                let layout = ctx.layout_of(ty);
                let scalar = evaluated.try_to_scalar_int()?;
                Some(Err(rustc_codegen_ssa::common::asm_const_to_str(ctx.tcx(), value.span, scalar, layout)))
            }
            // A static named in the assembly is there by its symbol, which every object of the program knows it
            // by.
            InlineAsmOperand::SymStatic { def_id } => {
                let symbol = ctx.tcx().symbol_name(rustc_middle::ty::Instance::mono(ctx.tcx(), *def_id)).to_string();
                let plain = symbol.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !plain || symbol.starts_with(|c: char| c.is_ascii_digit()) {
                    return None;
                }
                rustc_codgen_clr_operand::static_data::add_static(*def_id, ctx);
                Some(Err(symbol))
            }
            _ => return None,
        });
    }
    let mut text = String::new();
    for piece in template {
        match piece {
            InlineAsmTemplatePiece::String(piece) => text.push_str(&template_text(piece)),
            InlineAsmTemplatePiece::Placeholder { operand_idx, modifier, .. } => match named.get(*operand_idx)?.as_ref()? {
                Ok(seat) => text.push_str(&format!("%{}[v{operand_idx}]", seat.width(*modifier)?)),
                Err(constant) => text.push_str(&template_text(constant)),
            },
        }
    }
    // Assembly that uses the stack must not write over what the C function keeps below the stack pointer, where
    // a function that calls nothing may keep 128 bytes. No operand is in memory, so the assembly does not see the
    // stack pointer move.
    let (skip, back) = if options.contains(InlineAsmOptions::NOSTACK) {
        ("", "")
    } else if options.contains(InlineAsmOptions::ATT_SYNTAX) {
        ("leaq -128(%%rsp), %%rsp\\n", "\\nleaq 128(%%rsp), %%rsp")
    } else {
        ("lea rsp, [rsp - 128]\\n", "\\nlea rsp, [rsp + 128]")
    };
    text = format!("{skip}{text}{back}");
    if !options.contains(InlineAsmOptions::ATT_SYNTAX) {
        text = format!(".intel_syntax noprefix\\n{text}\\n.att_syntax prefix");
    }
    if !options.contains(InlineAsmOptions::PRESERVES_FLAGS) {
        written.clobbers.push("\"cc\"".into());
    }
    if !options.contains(InlineAsmOptions::NOMEM) {
        written.clobbers.push("\"memory\"".into());
    }
    let volatile = if options.contains(InlineAsmOptions::PURE) { "" } else { "volatile " };
    let unreachable = if options.contains(InlineAsmOptions::NORETURN) { "__builtin_unreachable();\n" } else { "" };
    let Written { params, args, before, seated, outputs, inputs, clobbers, unseated, after } = written;
    let (outputs, inputs, clobbers) = (outputs.join(", "), inputs.join(", "), clobbers.join(", "));
    let body = format!(
        "#if defined(__TINYC__)\nfprintf(stderr, \"Assembly this C compiler has no assembler for\\n\"); abort();\n#else\n\
         typedef char rcl_asm_v16 __attribute__((vector_size(16), may_alias));\n{before}{seated}\
         __asm__ {volatile}(\"{text}\" : {outputs} : {inputs} : {clobbers});\n{unseated}{after}{unreachable}#endif"
    );
    // The name says the whole function, which other crates can hold too: the program keeps one of each.
    let kinds: Vec<String> = (params.iter())
        .map(|param| match param {
            Type::Int(int) => format!("{int:?}"),
            Type::Float(float) => format!("{float:?}"),
            _ => "pointer".into(),
        })
        .collect();
    let name = format!("rcl_asm_{}", cilly::utilis::encode(cilly::calculate_hash(&(&body, kinds))));
    let (name, sig) = (ctx.alloc_string(name), ctx.sig(params, Type::Void));
    let main = *ctx.main_module();
    let lib = ctx.alloc_string(format!("{}{body}", cilly::C_BODY_LIB));
    let function = MethodRef::new(main, name, sig, MethodKind::Static, vec![].into());
    let site = ctx.alloc_methodref(function.clone());
    // A crate can hold the same assembly many times over: each generic function it is written in.
    if ctx.method_ref_to_def(site).is_none() {
        let written = cilly::MethodImpl::Extern { lib, preserve_errno: false };
        let function = function.into_def(written, cilly::Access::Public, ctx);
        ctx.new_method(function);
    }
    Some(V1Root::Call { site, args: args.into() })
}
