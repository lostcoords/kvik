#!/bin/sh
# Build the bytecode front end with the vendored quickjs-ng of kvik and the tuned JIT. Run from spikes/kernels.
set -e
Q=../../crates/kvik-engine-sys/quickjs
mkdir -p target/qjs
for f in libregexp libunicode dtoa; do clang -O2 -DNDEBUG -funsigned-char -fwrapv -D_GNU_SOURCE -w -c $Q/$f.c -o target/qjs/$f.o; done
clang -O2 -DNDEBUG -w -Isljit/sljit_src -c sljit/sljit_src/sljitLir.c -o target/qjs/sljit.o
clang -O2 -DNDEBUG -w -Isljit/sljit_src -Icsrc -c csrc/jit2.c -o target/qjs/jit2.o
clang -O2 -DNDEBUG -funsigned-char -fwrapv -D_GNU_SOURCE -w -I$Q -c qjs/front.c -o target/qjs/front.o
clang -o target/qjs/front target/qjs/*.o -lm
