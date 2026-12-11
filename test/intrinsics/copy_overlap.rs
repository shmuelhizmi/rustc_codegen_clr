//! `ptr::copy` between ranges that overlap, at sizes a C compiler copies inline.
use std::hint::black_box;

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
    assert_eq!(values, [1, 2, 3, 3, 4, 5, 6, 7, 8]);
    shift_left(&mut values, black_box(0));
    assert_eq!(values, [2, 3, 3, 4, 5, 6, 7, 8, 8]);
    // What a sorted map does when a key goes into the middle of a node.
    let mut map = std::collections::BTreeMap::new();
    let mut order = black_box(7u32);
    let mut expected = Vec::new();
    while expected.len() < 40 {
        order = order.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let key = format!("key-{:03}", (order >> 8) % 500);
        if map.insert(key.clone(), key.len()).is_none() {
            expected.push(key);
        }
    }
    expected.sort();
    assert_eq!(map.keys().cloned().collect::<Vec<_>>(), expected);
}
