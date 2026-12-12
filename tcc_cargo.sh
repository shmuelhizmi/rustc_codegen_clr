#!/bin/bash
# tcc_cargo.sh <cargo arguments>: runs cargo in the current directory with this backend in place of LLVM, for a
# quick build of a workspace's tests: `tcc_cargo.sh nextest run -p some-crate`.
#
# The backend writes each crate as C and compiles it to an object file of its own. tcc compiles the crates the
# profile builds at no more than the first level of optimisation, gcc the rest at -O1, and mold links. Build scripts,
# proc macros and what they depend on stay on LLVM. Panics unwind, as in a build with LLVM.
#
# What the build needs is made on the first run and kept under target/tcc-cargo/<backend commit> of this checkout:
# the backend, tcc from the commit pinned below, and the standard library compiled once by the backend. The commit
# is part of every path cargo is given, so a build after the backend moved starts again by itself.
#
# Needs an x86_64 Linux with rustup, git, make, gcc and mold, and a workspace on the compiler this checkout's
# rust-toolchain.toml names. The target directory is target/tcc of the current
# directory unless CARGO_TARGET_DIR names another; it shares nothing with a build by LLVM.
#
# TCC_CARGO_OPTIMISED names crates of the workspace, as rustc names them (counting_alloc, not counting-alloc),
# with spaces between: gcc compiles them, whatever level the profile gives them. It is for the small crate every
# test runs through, a global allocator or a lock, where tcc's code costs each test more than gcc's build costs
# once. Cargo does not see the list change: a crate added to it or taken off is built again only when its source
# is touched or the target directory is emptied.
set -euo pipefail
tcc_repository=https://github.com/shmuelhizmi/tinycc
tcc_commit=8a4ebcf1d87b2674ba8c6aab29d1be686c2c2a76
target=x86_64-unknown-linux-gnu

[ "$(uname -sm)" = "Linux x86_64" ] || { echo "tcc_cargo: tcc's patches are for x86_64 Linux; this is $(uname -sm)" >&2; exit 2; }
for tool in rustup git make gcc mold; do
  command -v "$tool" > /dev/null || { echo "tcc_cargo: $tool is not installed" >&2; exit 2; }
done

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The backend is a part of the compiler it was built for, and of no other.
ours=$(cd "$here" && rustc --version) theirs=$(rustc --version)
[ "$ours" = "$theirs" ] || { echo "tcc_cargo: the backend is built for $ours; this directory builds with $theirs" >&2; exit 2; }
made="$here/target/tcc-cargo/$(git -C "$here" rev-parse HEAD)"
backend="$made/librustc_codegen_clr.so"
tcc="$made/tcc/bin/tcc"
sysroot="$made/sysroot"
export RUSTC_BOOTSTRAP=1 C_MODE=1 C_OBJECTS=1

# The rustc flags of a crate built for the target. tcc's code calls its runtime library for what other compilers do
# inline, so it is linked whoever compiled the crate. Every crate offers the copies it made of generic functions
# to the crates that use it, the standard library too, as only a crate built without optimisation does by
# itself: a crate then compiles no copy of its own of a function a crate before it compiled, and the copy it
# runs is the one gcc made.
target_flags() {
  local runtime
  runtime="$("$tcc" -print-search-dirs | sed -n 's/^install: //p')/libtcc1.a"
  echo "-Cpanic=unwind -Zcodegen-backend=$backend -Zshare-generics=yes -Clink-arg=-fuse-ld=mold -Clink-arg=-lm -Clink-arg=$runtime"
}

make_backend() {
  (cd "$here" && cargo build --release --locked) >&2
  cp "$here/target/release/librustc_codegen_clr.so" "$backend"
}

make_tcc() {
  local source="$made/tinycc"
  git init -q "$source"
  git -C "$source" fetch -q --depth 1 "$tcc_repository" "$tcc_commit"
  git -C "$source" checkout -q FETCH_HEAD
  (cd "$source" && ./configure --prefix="$made/tcc" && make -j"$(nproc)" && make install) > "$made/tcc.log" 2>&1 \
    || { tail -20 "$made/tcc.log" >&2; return 1; }
}

# The standard library, as the libraries of a sysroot: a build that names it with --sysroot links it as it would the
# toolchain's own, and cargo builds none.
make_sysroot() {
  local build="$made/sysroot-build" libraries="$sysroot/lib/rustlib/$target/lib"
  rm -rf "$build" "$sysroot"
  mkdir -p "$build/src" "$build/.cargo" "$libraries"
  echo 'fn main() {}' > "$build/src/main.rs"
  printf '[package]\nname = "sysroot"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n' > "$build/Cargo.toml"
  printf '[build]\ntarget = "%s"\n[unstable]\nbuild-std = ["core", "alloc", "std", "panic_unwind", "test"]\n' "$target" \
    > "$build/.cargo/config.toml"
  cp "$here/rust-toolchain.toml" "$build/"
  (cd "$build" && CC=gcc RUSTFLAGS="$(target_flags)" CARGO_TARGET_DIR="$build/target" cargo build --release) \
    > "$made/sysroot.log" 2>&1 || { tail -20 "$made/sysroot.log" >&2; return 1; }
  find "$build/target/$target/release" -name '*.rlib' -exec cp {} "$libraries/" \;
  rm -rf "$build"
}

# Each part is made once: its mark is written when it is whole. One run makes them at a time.
mkdir -p "$made"
exec 9> "$made/lock"
flock 9
for part in backend tcc sysroot; do
  [ -e "$made/$part.made" ] && continue
  echo "tcc_cargo: making the $part in $made" >&2
  "make_$part"
  touch "$made/$part.made"
done
exec 9>&-

# tcc inlines nothing and keeps no value in a register, so the compiler's own optimiser does it on MIR before the C
# is written: it inlines small functions at every level of optimisation and across crates. The flags go to the
# crates of the workspace alone, which are the ones tcc compiles: gcc inlines for itself in the dependencies, where
# the flags only made more C for it. The wrapper is bash: a shell that drops the environment variables whose names
# it could not assign (cargo's CARGO_BIN_EXE_<name> of a name with a dash) breaks the crates that read them.
#
# A crate the profile builds at the first level of optimisation is built at none. At a level above none the
# compiler writes a copy of an inline function into each of a crate's parts that calls it, for the code generator
# to inline there, and tcc inlines nothing: a third of a large crate's C was such copies. At none it writes one
# for the crate. The MIR optimiser runs as the flags say at either level. A crate TCC_CARGO_OPTIMISED names is
# built at the second level instead, the last level named being the one the compiler takes: that is where the
# backend hands a crate to gcc.
wrapper="$made/workspace-rustc"
cat > "$wrapper.$$" <<'WRAPPER'
#!/bin/bash
args=("$@")
name=
for at in "${!args[@]}"; do
  [ "${args[$at]}" != --crate-name ] || name=${args[$((at + 1))]}
done
case " $TCC_CARGO_OPTIMISED " in
  *" ${name:-none} "*) exec "${args[@]}" $TCC_CARGO_WORKSPACE_FLAGS -Copt-level=2 ;;
esac
for at in "${!args[@]}"; do
  [ "${args[$at]}" != opt-level=1 ] || args[$at]=opt-level=0
done
exec "${args[@]}" $TCC_CARGO_WORKSPACE_FLAGS
WRAPPER
chmod +x "$wrapper.$$" && mv "$wrapper.$$" "$wrapper"
export RUSTC_WORKSPACE_WRAPPER="$wrapper"
export TCC_CARGO_WORKSPACE_FLAGS="-Zmir-opt-level=3 -Zinline-mir=yes -Zinline-mir-threshold=500 -Zinline-mir-hint-threshold=1000 -Zcross-crate-inline-threshold=300"
export CC=gcc CC_FAST="$tcc"
# The flags are the target's alone: what runs on the host while building keeps LLVM and is linked by mold.
export CARGO_UNSTABLE_TARGET_APPLIES_TO_HOST=true CARGO_TARGET_APPLIES_TO_HOST=false CARGO_UNSTABLE_HOST_CONFIG=true
export CARGO_HOST_RUSTFLAGS="-Zthreads=8 -Clink-arg=-fuse-ld=mold"
# The standard library's checks of what unsafe code must keep (an index in range, a sum that fits, a pointer
# aligned) are each a function: LLVM folds it into its caller, tcc calls it, once for every step of a loop over a
# range. They are left out here; a build by LLVM keeps them.
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="$(target_flags) -Zthreads=8 -Zub-checks=no --sysroot $sysroot"
# The backend names no vector feature, and ring does not compile without the two every x86_64 has.
export CRATE_TARGET_FEATURES="ring=sse,sse2"
# tcc gives every variable of a function a place of its own on the stack, so a thread needs more of it than the
# 2 MiB the standard library gives one that asks for no size.
export RUST_MIN_STACK="${RUST_MIN_STACK:-16777216}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/tcc}"
exec cargo "$@"
