//! A closure that holds nothing, made a function pointer and called through it in the function that made it.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");
struct Run {
    moved: u32,
    flips: u64,
}
// Each of these is inlined where it is called, so the pointer is made and called in one function.
#[inline(always)]
fn total(runs: &[Run], field: fn(&Run) -> u64) -> u64 {
    let mut sum = 0_u64;
    for run in runs {
        sum = sum.saturating_add(field(run));
    }
    sum
}
#[inline(always)]
fn joined(join: fn(u64, u64) -> u64, a: u64, b: u64) -> u64 {
    join(a, b)
}
#[inline(always)]
fn told(tell: fn(&mut u32), count: &mut u32) {
    tell(count);
    tell(count);
}
#[inline(always)]
fn made(make: fn() -> (u64, u8)) -> (u64, u8) {
    make()
}
#[inline(never)]
fn sums(runs: &[Run]) -> (u64, u64, u64) {
    (
        total(runs, |run| u64::from(run.moved)),
        total(runs, |run| run.flips),
        total(runs, |run| run.flips.abs_diff(u64::from(run.moved))),
    )
}
fn main() {
    let runs = [Run { moved: 2, flips: 5 }, Run { moved: 9, flips: 7 }];
    test_eq!(sums(black_box(&runs)), (11, 12, 5));
    test_eq!(sums(black_box(&[])), (0, 0, 0));
    let big = [Run { moved: 1, flips: u64::MAX }, Run { moved: 1, flips: 3 }];
    test_eq!(sums(black_box(&big)), (2, u64::MAX, u64::MAX));
    test_eq!(joined(|a, b| a * 10 + b, black_box(4), black_box(2)), 42);
    let mut count = 0;
    told(|count| *count += 3, black_box(&mut count));
    test_eq!(count, 6);
    test_eq!(made(|| (7, 9)), (7, 9));
}
