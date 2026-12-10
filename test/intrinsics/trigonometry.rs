#![feature(
    lang_items,
    adt_const_params,
    associated_type_defaults,
    core_intrinsics,
    unsized_const_params
)]
#![allow(internal_features, incomplete_features, unused_variables, dead_code)]
include!("../common.rs");
extern crate core;

unsafe fn cosf32(x: f32) -> f32 {
    core::intrinsics::cos(x)
}
unsafe fn cosf64(x: f64) -> f64 {
    core::intrinsics::cos(x)
}
unsafe fn sinf32(x: f32) -> f32 {
    core::intrinsics::sin(x)
}
unsafe fn sinf64(x: f64) -> f64 {
    core::intrinsics::sin(x)
}

unsafe fn fabsf32(x: f32) -> f32 {
    core::intrinsics::fabs(x)
}
unsafe fn fabsf64(x: f64) -> f64 {
    core::intrinsics::fabs(x)
}

fn main() {
    let x = 2.0 * core::f32::consts::PI;
    let abs_difference = unsafe { fabsf32(cosf32(x) - 1.0) };
    test!(abs_difference <= black_box(f32::EPSILON));
    let x = 2.0 * core::f64::consts::PI;
    let abs_difference = unsafe { fabsf64(cosf64(x) - 1.0) };
    test!(abs_difference <= black_box(f64::EPSILON));
    let x = 2.0 * core::f32::consts::FRAC_PI_2;
    let abs_difference = unsafe { fabsf32(sinf32(x)) };
    test!(abs_difference <= black_box(f32::EPSILON));
    let x = 2.0 * core::f64::consts::FRAC_PI_2;
    let abs_difference = unsafe { fabsf64(sinf64(x)) };
    test!(abs_difference <= black_box(f64::EPSILON));
}
