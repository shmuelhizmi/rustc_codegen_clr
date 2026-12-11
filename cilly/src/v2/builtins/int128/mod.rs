use crate::{
    asm::MissingMethodPatcher, Assembly, BasicBlock, BinOp, BranchCond, CILNode, CILRoot, ClassRef,
    Const, Int, MethodImpl, Type,
};

fn op_direct(
    asm: &mut Assembly,
    patcher: &mut MissingMethodPatcher,
    lhs: Int,
    _rhs: Int,
    op: BinOp,
) {
    let name = asm.alloc_string(format!("{op}_{lhs}", op = op.name(), lhs = lhs.name()));
    let generator = move |_, asm: &mut Assembly| {
        let op = asm.biop(CILNode::LdArg(0), CILNode::LdArg(1), op);
        let ret = asm.alloc_root(CILRoot::Ret(op));
        MethodImpl::MethodBody {
            blocks: vec![BasicBlock::new(vec![ret], 0, None)],
            locals: vec![],
        }
    };
    patcher.insert(name, Box::new(generator));
}
fn op_indirect(
    asm: &mut Assembly,
    patcher: &mut MissingMethodPatcher,
    lhs_type: Int,
    rhs_type: Int,
    op: BinOp,
    ret_type: Type,
) {
    let name = asm.alloc_string(format!(
        "{op}_{lhs_type}",
        op = op.name(),
        lhs_type = lhs_type.name()
    ));
    let generator = move |_, asm: &mut Assembly| {
        let lhs = asm.alloc_node(CILNode::LdArg(0));
        let rhs = asm.alloc_node(CILNode::LdArg(1));
        let class = lhs_type.class(asm);
        let class = asm[class].clone();
        let call_op = class.static_mref(
            &[Type::Int(lhs_type), Type::Int(rhs_type)],
            ret_type,
            asm.alloc_string(op.dotnet_name()),
            asm,
        );
        let call = asm.alloc_node(CILNode::call(call_op, [lhs, rhs]));
        let ret = asm.alloc_root(CILRoot::Ret(call));
        MethodImpl::MethodBody {
            blocks: vec![BasicBlock::new(vec![ret], 0, None)],
            locals: vec![],
        }
    };
    patcher.insert(name, Box::new(generator));
}
pub fn generate_int128_ops(asm: &mut Assembly, patcher: &mut MissingMethodPatcher, direct: bool) {
    const OPS: [BinOp; 8] = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Or,
        BinOp::XOr,
        BinOp::And,
        BinOp::Rem,
        BinOp::Div,
    ];
    const SHIFTS: [BinOp; 2] = [BinOp::Shl, BinOp::Shr];
    const CMPS: [BinOp; 3] = [BinOp::Lt, BinOp::Gt, BinOp::Eq];
    let ints = [Int::U128, Int::I128];
    for op in OPS {
        for int in ints {
            if direct {
                op_direct(asm, patcher, int, int, op);
            } else {
                op_indirect(asm, patcher, int, int, op, Type::Int(int));
            }
        }
    }
    for op in SHIFTS {
        for int in ints {
            if direct {
                op_direct(asm, patcher, int, Int::I32, op);
            } else {
                op_indirect(asm, patcher, int, Int::I32, op, Type::Int(int));
            }
        }
    }
    for op in CMPS {
        for int in ints {
            if direct {
                op_direct(asm, patcher, int, int, op);
            } else {
                op_indirect(asm, patcher, int, int, op, Type::Bool);
            }
        }
    }
}
/// Whether `lhs * rhs` fits a signed 128-bit integer.
pub fn i128_mul_ovf_check(asm: &mut Assembly, patcher: &mut MissingMethodPatcher) {
    mul_fits(asm, patcher, Int::I128);
}
/// Whether `lhs * rhs` fits an unsigned 128-bit integer.
pub fn u128_mul_ovf_check(asm: &mut Assembly, patcher: &mut MissingMethodPatcher) {
    mul_fits(asm, patcher, Int::U128);
}
/// The function `{i,u}128_mul_ovf_check(lhs, rhs)`: whether the product fits. It does when dividing the wrapped
/// product by `rhs` gives `lhs` back. Two cases never reach the division: a zero `rhs`, whose product always
/// fits, and a `rhs` of -1, whose product fits unless `lhs` is the least value (dividing that by -1 traps).
fn mul_fits(asm: &mut Assembly, patcher: &mut MissingMethodPatcher, int: Int) {
    let signed = int == Int::I128;
    let suffix = if signed { "i128" } else { "u128" };
    let name = asm.alloc_string(format!("{suffix}_mul_ovf_check"));
    let generator = move |_, asm: &mut Assembly| {
        let tpe = Type::Int(int);
        let lhs = asm.alloc_node(CILNode::LdArg(0));
        let rhs = asm.alloc_node(CILNode::LdArg(1));
        let main_module = *asm.main_module();
        let main_module = asm[main_module].clone();
        let eq_name = asm.alloc_string(format!("eq_{suffix}"));
        let eq = main_module.static_mref(&[tpe, tpe], Type::Bool, eq_name, asm);
        let mul_name = asm.alloc_string(format!("mul_{suffix}"));
        let mul = main_module.static_mref(&[tpe, tpe], tpe, mul_name, asm);
        let div_name = asm.alloc_string(format!("div_{suffix}"));
        let div = main_module.static_mref(&[tpe, tpe], tpe, div_name, asm);
        let constant = |value: i128, asm: &mut Assembly| {
            #[allow(clippy::cast_sign_loss)]
            let value = if signed {
                Const::I128(value)
            } else {
                Const::U128(value as u128)
            };
            asm.alloc_node(value)
        };
        let unless = |cond, target, asm: &mut Assembly| {
            asm.alloc_root(CILRoot::Branch(Box::new((
                target,
                0,
                Some(BranchCond::False(cond)),
            ))))
        };
        let zero = constant(0, asm);
        let rhs_zero = asm.alloc_node(CILNode::call(eq, [rhs, zero]));
        let ret_true = asm.alloc_node(Const::Bool(true));
        let ret_true = asm.alloc_root(CILRoot::Ret(ret_true));
        let product = asm.alloc_node(CILNode::call(mul, [lhs, rhs]));
        let recomputed = asm.alloc_node(CILNode::call(div, [product, rhs]));
        let same = asm.alloc_node(CILNode::call(eq, [recomputed, lhs]));
        let ret_same = asm.alloc_root(CILRoot::Ret(same));
        let mut blocks = vec![BasicBlock::new(
            vec![unless(rhs_zero, 1, asm), ret_true],
            0,
            None,
        )];
        if signed {
            let minus_one = constant(-1, asm);
            let rhs_minus_one = asm.alloc_node(CILNode::call(eq, [rhs, minus_one]));
            let least = constant(i128::MIN, asm);
            let lhs_least = asm.alloc_node(CILNode::call(eq, [lhs, least]));
            let no = asm.alloc_node(Const::Bool(false));
            let fits = asm.alloc_node(CILNode::BinOp(lhs_least, no, BinOp::Eq));
            let ret_fits = asm.alloc_root(CILRoot::Ret(fits));
            blocks.push(BasicBlock::new(
                vec![unless(rhs_minus_one, 2, asm), ret_fits],
                1,
                None,
            ));
            blocks.push(BasicBlock::new(vec![ret_same], 2, None));
        } else {
            blocks.push(BasicBlock::new(vec![ret_same], 1, None));
        }
        MethodImpl::MethodBody {
            blocks,
            locals: vec![],
        }
    };
    patcher.insert(name, Box::new(generator));
}
