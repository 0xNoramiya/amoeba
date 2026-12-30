#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Builds rig/boring with a real BoringSSL, at one fixed commit. Needs git, cmake and a C++ compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
commit=f24cd3cd5e22fcfda0080cfe2da127db5b26e8d3 at=${XDG_CACHE_HOME:-$HOME/.cache}/amoeba/boringssl
if [ "$(git -C "$at" rev-parse HEAD 2>/dev/null)" != $commit ]; then
	rm -rf "$at"
	git init -q "$at"
	git -C "$at" fetch -q --depth 1 https://boringssl.googlesource.com/boringssl $commit
	git -C "$at" checkout -q FETCH_HEAD
fi
cmake -S "$at" -B "$at/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF >/dev/null
cmake --build "$at/build" --target crypto -j "$(nproc)" >/dev/null
gcc -O2 -I"$at/include" -c rig/boring.c -o rig/boring.o
g++ -static -o rig/boring rig/boring.o "$at/build/libcrypto.a" -lpthread
rm rig/boring.o
