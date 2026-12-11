//! Arithmetic on 128-bit integers that tells whether it left the range, and the kinds that stop at its ends.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");
fn main() {
    let big = u128::MAX / 3;
    test_eq!(black_box(300_000_u128).overflowing_mul(10), (3_000_000, false));
    test_eq!(black_box(big).overflowing_mul(4).1, true);
    test_eq!(black_box(1_u128 << 64).overflowing_mul(1 << 63), (1 << 127, false));
    test_eq!(black_box(big).overflowing_mul(0), (0, false));
    test_eq!(black_box(0_u128).overflowing_mul(big), (0, false));
    test_eq!(black_box(300_000_u128).checked_mul(10), Some(3_000_000));
    test_eq!(black_box(big).checked_mul(4), None);
    test_eq!(black_box(300_000_u128).saturating_mul(10), 3_000_000);
    test_eq!(black_box(big).saturating_mul(4), u128::MAX);
    test_eq!(black_box(300_000_u128).saturating_add(10), 300_010);
    test_eq!(black_box(u128::MAX).saturating_add(4), u128::MAX);
    test_eq!(black_box(300_000_u128).saturating_sub(10), 299_990);
    test_eq!(black_box(3_u128).saturating_sub(4), 0);

    test_eq!(black_box(-300_000_i128).overflowing_mul(10), (-3_000_000, false));
    test_eq!(black_box(i128::MAX).overflowing_mul(2), (-2, true));
    test_eq!(black_box(i128::MIN).overflowing_mul(-1), (i128::MIN, true));
    test_eq!(black_box(i128::MAX).overflowing_mul(-1), (i128::MIN + 1, false));
    test_eq!(black_box(i128::MIN).overflowing_mul(0), (0, false));
    test_eq!(black_box(-300_000_i128).saturating_add(10), -299_990);
    test_eq!(black_box(i128::MAX).saturating_add(2), i128::MAX);
    test_eq!(black_box(i128::MIN).saturating_add(-2), i128::MIN);
    test_eq!(black_box(-300_000_i128).saturating_sub(10), -300_010);
    test_eq!(black_box(i128::MIN).saturating_sub(2), i128::MIN);
    test_eq!(black_box(i128::MAX).saturating_sub(-2), i128::MAX);
    test_eq!(black_box(i128::MIN).saturating_mul(2), i128::MIN);
    test_eq!(black_box(i128::MIN).saturating_mul(-2), i128::MAX);
}
