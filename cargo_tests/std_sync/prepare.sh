#!/bin/bash
# Copies the standard library's `sync`, `thread` and `thread_local` tests from the toolchain's `rust-src` into
# `tests/`, and names the unstable features they use.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
src=$(rustc --print sysroot)/lib/rustlib/src/rust/library/std/tests
[ -d "$src/sync" ] || { echo "no standard library tests in $src: add the rust-src component" >&2; exit 1; }
rm -rf tests && mkdir tests
cp -r "$src/sync" "$src/thread_local" "$src/common" "$src/thread.rs" tests/
# In the compiler's tree these tests see the standard library's unstable items without naming a feature; outside
# of it each feature is named.
sed -i '1i #![feature(sync_poison_mod)]' tests/sync/lib.rs
echo "copied $(grep -r -c '#\[test\]' tests | awk -F: '{n+=$2} END{print n}') tests from $src"
