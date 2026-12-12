//! A value wrapped in another, at each of the turns a wrapper is built at: what the wrapper holds is the value,
//! and what was copied before it was wrapped stays what it was.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");

#[derive(Clone, Copy, PartialEq, Eq)]
struct Inner {
    a: u64,
    b: u64,
    c: [u64; 3],
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Middle {
    tag: u32,
    inner: Inner,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Outer {
    middle: Middle,
    count: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    Nothing,
    One(Inner),
    Two(Inner, Inner),
}

#[inline(never)]
fn wrap(a: u64, b: u64) -> Outer {
    let inner = Inner { a, b, c: [a, b, a ^ b] };
    let middle = Middle { tag: 7, inner };
    Outer { middle, count: 2 }
}
// The inner value is changed after it was copied into the wrapper: the wrapper keeps the copy.
#[inline(never)]
fn wrap_then_change(a: u64) -> (Middle, Inner) {
    let mut inner = Inner { a, b: 1, c: [0; 3] };
    let middle = Middle { tag: 1, inner };
    inner.b = 2;
    (middle, inner)
}
// A wrapper built again at each pass of a loop from a value that is changed between passes.
#[inline(never)]
fn wrapped_in_a_loop(rounds: u64) -> u64 {
    let mut sum = 0;
    let mut outer = wrap(0, 0);
    for round in 0..rounds {
        let inner = Inner { a: round, b: outer.middle.inner.b + 1, c: [round; 3] };
        let middle = Middle { tag: outer.middle.tag + 1, inner };
        outer = Outer { middle, count: outer.count + 1 };
        outer.middle.inner.c[1] += 5;
        sum += outer.middle.inner.b + outer.middle.inner.c[1] + u64::from(outer.middle.tag);
    }
    sum + outer.count as u64
}
#[inline(never)]
fn held(which: u8, a: u64) -> Held {
    let inner = Inner { a, b: a + 1, c: [a; 3] };
    match which {
        0 => Held::Nothing,
        1 => Held::One(inner),
        _ => Held::Two(inner, Inner { a: a + 2, ..inner }),
    }
}
// The wrapper's own field is read while the value to wrap in it is worked out.
#[inline(never)]
fn rewrapped(mut outer: Outer) -> Outer {
    let inner = Inner { a: outer.middle.inner.b, b: outer.middle.inner.a, c: outer.middle.inner.c };
    outer.middle.inner = inner;
    let middle = Middle { tag: outer.middle.tag * 2, inner: outer.middle.inner };
    outer.middle = middle;
    outer
}
#[inline(never)]
fn some_of(value: Option<Inner>, a: u64) -> Option<Option<Middle>> {
    let inner = value.unwrap_or(Inner { a, b: a, c: [a; 3] });
    let middle = Middle { tag: 3, inner };
    Some(Some(middle))
}

fn main() {
    let outer = wrap(black_box(3), black_box(5));
    test_eq!(outer.middle.inner.a, 3);
    test_eq!(outer.middle.inner.b, 5);
    test_eq!(outer.middle.inner.c[2], 6);
    test_eq!(outer.middle.tag, 7);
    test_eq!(outer.count, 2);

    let (middle, inner) = wrap_then_change(black_box(9));
    test_eq!(middle.inner.b, 1);
    test_eq!(inner.b, 2);
    test_eq!(middle.inner.a, 9);

    test_eq!(wrapped_in_a_loop(black_box(4)), 6 + (1 + 5 + 8) + (2 + 6 + 9) + (3 + 7 + 10) + (4 + 8 + 11));

    test_eq!(held(black_box(0), 4) == Held::Nothing, true);
    test_eq!(held(black_box(1), 4) == Held::One(Inner { a: 4, b: 5, c: [4; 3] }), true);
    let two = held(black_box(2), 4);
    test_eq!(two == Held::Two(Inner { a: 4, b: 5, c: [4; 3] }, Inner { a: 6, b: 5, c: [4; 3] }), true);

    let again = rewrapped(black_box(outer));
    test_eq!(again.middle.inner.a, 5);
    test_eq!(again.middle.inner.b, 3);
    test_eq!(again.middle.tag, 14);
    test_eq!(again.count, 2);

    let wrapped = some_of(black_box(None), black_box(8));
    test_eq!(wrapped.unwrap().unwrap().inner.c[1], 8);
    test_eq!(wrapped.unwrap().unwrap().tag, 3);
    let wrapped = some_of(black_box(Some(Inner { a: 1, b: 2, c: [3; 3] })), 0);
    test_eq!(wrapped.unwrap().unwrap().inner.b, 2);
}
