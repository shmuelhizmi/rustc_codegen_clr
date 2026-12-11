//! A branch on the order of two floats takes the false side when either is no number, however the test is written.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");
#[inline(never)]
fn branches(a: f64, b: f64) -> u32 {
    let mut bits = 0;
    if a < b {
        bits |= 1
    }
    if a <= b {
        bits |= 2
    }
    if a > b {
        bits |= 4
    }
    if a >= b {
        bits |= 8
    }
    if a == b {
        bits |= 16
    }
    if a != b {
        bits |= 32
    }
    if !(a < b) {
        bits |= 64
    }
    if !(a >= b) {
        bits |= 128
    }
    if a > 0.0 {
        bits |= 256
    }
    if a.is_finite() && a > 0.0 {
        bits |= 512
    }
    bits
}
#[inline(never)]
fn single(a: f32, b: f32) -> u32 {
    let mut bits = 0;
    if a < b {
        bits |= 1
    }
    if a > b {
        bits |= 2
    }
    if a >= b {
        bits |= 4
    }
    if !(a <= b) {
        bits |= 8
    }
    bits
}
#[inline(never)]
fn permille(share: f64) -> u32 {
    let scaled = share * 1000.0;
    (0..=1000_u32)
        .find(|n| f64::from(*n) + 0.5 > scaled)
        .unwrap_or(if scaled > 0.0 { 1000 } else { 0 })
}
#[inline(never)]
fn factor_milli(factor: f64) -> u64 {
    if factor.is_finite() && factor > 0.0 {
        (factor * 1000.0) as u64
    } else {
        1000
    }
}
#[inline(never)]
fn least(values: &[f64]) -> usize {
    let mut best = 0;
    for (at, value) in values.iter().enumerate() {
        if *value < values[best] {
            best = at;
        }
    }
    best
}
fn main() {
    let nan = black_box(f64::NAN);
    test_eq!(branches(black_box(1.0), black_box(2.0)), 931);
    test_eq!(branches(black_box(2.0), black_box(1.0)), 876);
    test_eq!(branches(black_box(1.0), black_box(1.0)), 858);
    test_eq!(branches(nan, black_box(1.0)), 224);
    test_eq!(branches(black_box(1.0), nan), 992);
    test_eq!(branches(nan, nan), 224);
    test_eq!(branches(black_box(f64::INFINITY), nan), 480);
    test_eq!(branches(black_box(-0.0), black_box(0.0)), 90);

    let nan_single = black_box(f32::NAN);
    test_eq!(single(black_box(1.0), black_box(2.0)), 1);
    test_eq!(single(black_box(2.0), black_box(1.0)), 14);
    test_eq!(single(black_box(1.0), black_box(1.0)), 4);
    test_eq!(single(nan_single, black_box(1.0)), 8);
    test_eq!(single(black_box(1.0), nan_single), 8);

    test_eq!(permille(black_box(0.5)), 500);
    test_eq!(permille(black_box(0.0004)), 0);
    test_eq!(permille(black_box(1.5)), 1000);
    test_eq!(permille(black_box(-0.2)), 0);
    test_eq!(permille(nan), 0);
    test_eq!(permille(black_box(f64::INFINITY)), 1000);
    test_eq!(permille(black_box(f64::NEG_INFINITY)), 0);

    test_eq!(factor_milli(black_box(0.5)), 500);
    test_eq!(factor_milli(black_box(1.5)), 1500);
    test_eq!(factor_milli(black_box(0.0)), 1000);
    test_eq!(factor_milli(black_box(-0.2)), 1000);
    test_eq!(factor_milli(nan), 1000);
    test_eq!(factor_milli(black_box(f64::INFINITY)), 1000);

    test_eq!(least(black_box(&[3.0, nan, 1.0, 2.0])), 2);
    test_eq!(least(black_box(&[nan, 3.0, 1.0])), 0);
}
