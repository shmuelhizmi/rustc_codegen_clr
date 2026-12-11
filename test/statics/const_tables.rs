//! Tables that are constants: indexed in loops, read whole, borrowed and passed on, and one a function changes its
//! own copy of. A constant is read where it lies, and the copy that is changed leaves it as it was.
#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");

const fn table() -> [[u32; 256]; 8] {
    let mut out = [[0_u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut k = 0;
        while k < 8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            k += 1;
        }
        out[0][i] = crc;
        i += 1;
    }
    let mut j = 1;
    while j < 8 {
        let mut i = 0;
        while i < 256 {
            out[j][i] = (out[j - 1][i] >> 8) ^ out[0][(out[j - 1][i] & 0xff) as usize];
            i += 1;
        }
        j += 1;
    }
    out
}
struct Tables<const N: usize>;
impl<const N: usize> Tables<N> {
    const TABLE: [[u32; 256]; 8] = table();
    const WORDS: [u64; N] = [0x0123_4567_89ab_cdef; N];
}
const K: [u32; 64] = {
    let mut k = [0_u32; 64];
    let mut i = 0;
    while i < 64 {
        k[i] = (i as u32).wrapping_mul(0x9e37_79b9) ^ 0x428a_2f98;
        i += 1;
    }
    k
};
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    name: [u8; 24],
    sides: [u16; 12],
    scale: f64,
}
const SHAPE: Shape = Shape { name: *b"a shape of twelve sides.", sides: [3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8], scale: 2.5 };

#[inline(never)]
fn crc<const N: usize>(data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for (at, byte) in data.iter().enumerate() {
        let j = at % 8;
        crc = Tables::<N>::TABLE[j][usize::from(*byte ^ (crc as u8))] ^ (crc >> 8) ^ (Tables::<N>::WORDS[at % N] as u32);
    }
    !crc
}
#[inline(never)]
fn rounds(mut state: [u32; 8], block: &[u32; 16]) -> [u32; 8] {
    for i in 0..64 {
        let t = state[7].wrapping_add(K[i]).wrapping_add(block[i % 16]).rotate_left(i as u32 % 13);
        state.rotate_right(1);
        state[0] = t ^ state[4];
    }
    state
}
#[inline(never)]
fn changed(mut own: [u32; 64], at: usize) -> u32 {
    own[at] = 7;
    own.iter().fold(0, |sum, v| sum ^ v)
}
#[inline(never)]
fn sum(values: &[u32]) -> u32 {
    values.iter().fold(0, |sum, v| sum.wrapping_add(*v))
}
#[inline(never)]
fn shapes(pick: usize) -> (u8, u16, f64, Shape, usize) {
    let mut own = SHAPE;
    own.sides[pick] += 100;
    let whole = SHAPE;
    let by_ref = &SHAPE;
    (SHAPE.name[pick], own.sides[pick] + SHAPE.sides[pick], whole.scale * by_ref.scale, own, by_ref.name.len())
}
fn main() {
    let mut data = [0_u8; 5000];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = (i as u32 * 31 % 251) as u8;
    }
    test_eq!(crc::<5>(black_box(&data)), 0x7479_6b44);
    test_eq!(crc::<3>(black_box(&data[..17])), 0xb547_b9de);
    test_eq!(
        rounds(black_box([1, 2, 3, 4, 5, 6, 7, 8]), black_box(&[9; 16])),
        [0xf863_f26c, 0x90b6_4d5b, 0xa7bc_60e1, 0x07a0_935d, 0x8d70_7a78, 0xae63_51ab, 0xb18c_d688, 0x7dd3_a3eb]
    );
    test_eq!(changed(K, black_box(3)), 3_873_303_732);
    test_eq!(changed(K, black_box(63)), 3_554_506_008);
    test_eq!(K[3], 2_553_037_491);
    test_eq!(sum(&K), 1_912_499_424);
    test_eq!(sum(&K[black_box(10)..20]), 443_018_665);
    test_eq!(sum(&Tables::<4>::TABLE[black_box(7)]), 4_294_967_168);
    let (name, sides, scale, own, len) = shapes(black_box(4));
    test_eq!(name, 97);
    test_eq!(sides, 110);
    test_eq!(scale, 6.25);
    test_eq!(own.sides, [3, 1, 4, 1, 105, 9, 2, 6, 5, 3, 5, 8]);
    test_eq!(own.name, SHAPE.name);
    test_eq!(len, 24);
    test_eq!(SHAPE.sides[4], 5);
    let copy = K;
    let again = black_box(copy);
    test_eq!(again == K, true);
    let mut total = 0_u64;
    for round in 0..20_u32 {
        total += u64::from(crc::<5>(black_box(&data[..(round as usize % 200) + 4800])));
    }
    test_ne!(total, 0);
}
