//! A niche in a 128-bit tag.
use std::hint::black_box;

enum TimeoutErr<T> {
    Timeout(T),
    Disconnected(T),
}

#[inline(never)]
fn pick(which: u32, value: u128) -> Result<(), TimeoutErr<u128>> {
    match which {
        0 => Ok(()),
        1 => Err(TimeoutErr::Timeout(value)),
        _ => Err(TimeoutErr::Disconnected(value)),
    }
}

fn main() {
    for which in 0..3_u32 {
        let got = match pick(black_box(which), black_box(7)) {
            Ok(()) => 0,
            Err(TimeoutErr::Timeout(value)) => 1 + value,
            Err(TimeoutErr::Disconnected(value)) => 2 + value,
        };
        assert_eq!(got, [0, 8, 9][which as usize]);
    }
}
