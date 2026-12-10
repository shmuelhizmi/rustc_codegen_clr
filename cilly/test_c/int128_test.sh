#!/bin/bash
# Builds int128_test.c with native __int128, with the emulation forced (gcc and clang, with and without
# optimisation) and with tcc, and compares every output with the native one.
# Usage: int128_test.sh [tcc]   (the path of tcc; `tcc` when left out)
set -u
here=$(cd "$(dirname "$0")" && pwd)
src=$here/int128_test.c
inc=$here/../src/v2/c_exporter
out=$(mktemp -d)
tcc=${1:-tcc}
build() { # name, compiler and flags...
  local name=$1
  shift
  if ! "$@" -I"$inc" "$src" -o "$out/$name" -lm 2> "$out/$name.err"; then
    echo "$name: BUILD FAILED"
    head -20 "$out/$name.err"
    return
  fi
  [ -s "$out/$name.err" ] && { echo "$name: warnings"; head -10 "$out/$name.err"; }
  "$out/$name" > "$out/$name.txt"
  echo "$name: exit $? lines $(wc -l < "$out/$name.txt") $(head -1 "$out/$name.txt")"
}
build native gcc -O0 -Wall -Wextra
build native-O2 gcc -O2 -Wall -Wextra
build native-clang clang -O0 -Wall -Wextra
build emulated gcc -O0 -Wall -Wextra -DRCL_EMULATE_INT128
build emulated-O2 gcc -O2 -Wall -Wextra -DRCL_EMULATE_INT128
build emulated-ubsan gcc -O1 -fsanitize=undefined -fno-sanitize-recover=undefined -DRCL_EMULATE_INT128
build emulated-clang clang -O2 -Wall -Wextra -DRCL_EMULATE_INT128
build tcc "$tcc" -Wall
for name in native-O2 native-clang emulated emulated-O2 emulated-ubsan emulated-clang tcc; do
  if [ ! -f "$out/$name.txt" ]; then
    echo "$name: no output"
  elif cmp -s <(tail -n +2 "$out/native.txt") <(tail -n +2 "$out/$name.txt"); then
    echo "$name: SAME as native"
  else
    echo "$name: DIFFERENT, $(diff <(tail -n +2 "$out/native.txt") <(tail -n +2 "$out/$name.txt") | grep -c '^>') lines; first:"
    # The lines before a difference name the inputs.
    diff -U 12 <(tail -n +2 "$out/native.txt") <(tail -n +2 "$out/$name.txt") | head -40
  fi
done
