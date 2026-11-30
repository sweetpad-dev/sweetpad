#!/usr/bin/env bash
# Final linker for the Rust executable. rustc owns main and its startup objects.
set -euo pipefail

sysroot=${SWEETPAD_MUSL_SYSROOT:?set to the architecture directory in the static Swift SDK}
runtime="$sysroot/usr/lib/swift_static/linux-static"
arch=$(basename "$sysroot")
archive="$SWEETPAD_SWIFTPM_LIBRARY_DIR/libSweetPadSwiftPM.a"
autolink=$(mktemp)
trap 'rm -f -- "$autolink"' EXIT
swift-autolink-extract "$archive" -o "$autolink"
mapfile -t libraries < <(LC_ALL=C sort -u "$autolink")

clang --target="$arch-swift-linux-musl" --sysroot="$sysroot" -fuse-ld=lld \
    -L"$runtime" -L"$sysroot/usr/lib" -L"$(dirname "$SWEETPAD_SQLITE_ARCHIVE")" "$@" \
    "$runtime/$arch/swiftrt.o" -Wl,--start-group \
    "${libraries[@]}" @"$runtime/static-executable-args.lnk" -lc++abi -lunwind -lc \
    "$sysroot/usr/lib/swift/clang/lib/linux/libclang_rt.builtins-$arch.a" \
    -Wl,--end-group
