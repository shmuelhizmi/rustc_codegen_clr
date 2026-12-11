//! What a static points to and can be written keeps to itself; one allocation has one address however it is
//! reached; two locals of one constant have two.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code, static_mut_refs)]
include!("../common.rs");
static mut FLAG: &mut [u8; 1] = &mut [0];
static mut OTHER_FLAG: &mut [u8; 1] = &mut [0];
static mut WIDE: &mut [u64; 2] = &mut [0, 0];
static ZERO: u8 = 0;
const ZEROS: [u8; 1] = [0];
const WIDE_ZEROS: [u64; 2] = [0, 0];
static WORDS: &[u64; 4] = &[1, 2, 3, 4];
const K: [u64; 4] = [1, 2, 3, 4];

#[inline(never)]
fn same(a: &[u64; 4], b: &[u64; 4]) -> bool {
    core::ptr::eq(a, b)
}
fn main() {
    unsafe {
        FLAG[black_box(0)] = 9;
        WIDE[black_box(1)] = 5;
    }
    let (flag, other, wide) = unsafe { (FLAG[0], OTHER_FLAG[0], *WIDE) };
    test_eq!(flag, 9);
    test_eq!(other, 0);
    test_eq!(wide, [0, 5]);
    test_eq!(ZERO, 0);
    test_eq!(black_box(ZEROS), [0]);
    test_eq!(black_box([0_u8; 1]), [0]);
    test_eq!(black_box(WIDE_ZEROS), [0, 0]);
    test_eq!(same(WORDS, black_box(WORDS)), true);
    let a = K;
    let b = K;
    test_eq!(same(black_box(&a), black_box(&b)), false);
    let mut total = 0;
    for i in 0..4 {
        total += K[black_box(i)] + a[i] + b[3 - i];
    }
    test_eq!(total, 30);
}
