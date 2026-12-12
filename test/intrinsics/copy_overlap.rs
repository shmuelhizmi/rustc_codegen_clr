//! `ptr::copy` between ranges that overlap, at sizes a C compiler copies inline.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");

// A key of this program's own: the standard library holds no map of it for a build to link to instead.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key(u64);

#[inline(never)]
fn shift_right(values: &mut [u64; 9], from: usize) {
    unsafe {
        let base = values.as_mut_ptr();
        std::ptr::copy(base.add(from), base.add(from + 1), 8 - from);
    }
}
#[inline(never)]
fn shift_left(values: &mut [u64; 9], to: usize) {
    unsafe {
        let base = values.as_mut_ptr();
        std::ptr::copy(base.add(to + 1), base.add(to), 8 - to);
    }
}
fn main() {
    let mut values = black_box([1u64, 2, 3, 4, 5, 6, 7, 8, 0]);
    shift_right(&mut values, black_box(2));
    test_eq!(values, [1, 2, 3, 3, 4, 5, 6, 7, 8]);
    shift_left(&mut values, black_box(0));
    test_eq!(values, [2, 3, 3, 4, 5, 6, 7, 8, 8]);
    // What a sorted map does when a key goes into the middle of a node.
    let mut map = std::collections::BTreeMap::new();
    let mut order = black_box(7u32);
    let (mut count, mut sum) = (0u64, 0u64);
    while count < 40 {
        order = order.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let key = u64::from((order >> 8) % 500);
        if map.insert(Key(key), Key(key + 1)).is_none() {
            count += 1;
            sum += key;
        }
    }
    let (mut seen, mut total, mut last) = (0u64, 0u64, None);
    for (key, value) in &map {
        test_eq!(last < Some(key.0), true);
        test_eq!(value.0, key.0 + 1);
        last = Some(key.0);
        seen += 1;
        total += key.0;
    }
    test_eq!((seen, total), (count, sum));
}
