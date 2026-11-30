#!/usr/bin/env bash
# On Linux, with the pinned Swift toolchain on PATH and its Static Linux SDK installed:
#   build-musl.sh <swift-sdks-directory> <scratch-directory>
# The native Rust musl target and musl-gcc are also required.
set -euo pipefail

if [[ $# != 2 ]]; then
    echo "usage: $0 <swift-sdks-directory> <scratch-directory>" >&2
    exit 2
fi
package=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$package/../.." && pwd)
sdks=$(realpath "$1")
mkdir -p "$2"
scratch=$(realpath "$2")
arch=$(uname -m)
rust_target="$arch-unknown-linux-musl"
swift_target="$arch-swift-linux-musl"
version=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["swift"])' "$repo/sweetpad-lib/ci/linux-toolchain.json")
if [[ $(swift --version) != *"Swift version $version ("* ]]; then
    echo "building embedded SwiftPM requires Swift $version on PATH" >&2
    exit 1
fi
export SWEETPAD_MUSL_SYSROOT
SWEETPAD_MUSL_SYSROOT=$(python3 - "$sdks" "$version" "$swift_target" <<'PY'
import json
import sys
from pathlib import Path
sdks, version, triple = sys.argv[1:]
for metadata in Path(sdks).glob(f"swift-{version}-RELEASE_static-linux-*.artifactbundle/info.json"):
    for artifact in json.loads(metadata.read_text())["artifacts"].values():
        for variant in artifact["variants"]:
            directory = metadata.parent / variant["path"]
            targets = json.loads((directory / "swift-sdk.json").read_text())["targetTriples"]
            if triple in targets:
                print((directory / targets[triple]["sdkRootPath"]).resolve())
                sys.exit(0)
sys.exit(f"Swift {version} static SDK for {triple} was not found in {sdks}")
PY
)

# Linux SwiftPM imports system SQLite. Compile the amalgamation already pinned in Package.resolved.
swift package --package-path "$package" --scratch-path "$scratch/swift" --force-resolved-versions resolve
sqlite_source="$scratch/swift/checkouts/swift-toolchain-sqlite/Sources/CSQLite"
sqlite="$scratch/sqlite"
mkdir -p "$sqlite/include" "$sqlite/lib"
cp "$sqlite_source/include/sqlite3.h" "$sqlite/include/"
clang --target="$swift_target" --sysroot="$SWEETPAD_MUSL_SYSROOT" -O2 -DSQLITE_OMIT_LOAD_EXTENSION=1 \
    -I"$sqlite/include" -c "$sqlite_source/sqlite3.c" -o "$sqlite/sqlite3.o"
export SWEETPAD_SQLITE_ARCHIVE="$sqlite/lib/libsqlite3.a"
llvm-ar rcs "$SWEETPAD_SQLITE_ARCHIVE" "$sqlite/sqlite3.o"

swift_args=(--package-path "$package" --scratch-path "$scratch/swift" --swift-sdks-path "$sdks"
    --swift-sdk "$swift_target" --build-system native --disable-index-store --force-resolved-versions
    -c release -j "${JOBS:-4}" -Xcc "-I$sqlite/include")
# Supplying host pkg-config paths would allow glibc archives into the musl link.
swift_build() {
    PKG_CONFIG_LIBDIR="$SWEETPAD_MUSL_SYSROOT/usr/lib/pkgconfig" PKG_CONFIG_SYSROOT_DIR="$SWEETPAD_MUSL_SYSROOT" \
        swift build "${swift_args[@]}" "$@"
}
swift_build --product SweetPadSwiftPM
export SWEETPAD_SWIFTPM_LIBRARY_DIR
SWEETPAD_SWIFTPM_LIBRARY_DIR=$(swift_build --show-bin-path)

cd "$repo"
export CARGO_TARGET_DIR="$scratch/cargo"
rust_target_env=${rust_target//-/_}
env "CC_$rust_target_env=musl-gcc" "CARGO_TARGET_${rust_target_env^^}_LINKER=musl-gcc" \
    cargo rustc --release --locked --target "$rust_target" -p sweetpad-cli --bin sweetpad \
        --features embedded-swiftpm -j "${JOBS:-4}" -- -C linker="$package/link-musl.sh"
binary="$CARGO_TARGET_DIR/$rust_target/release/sweetpad"
if readelf -lW "$binary" | grep -qw INTERP || readelf -dW "$binary" | grep -q '(NEEDED)'; then
    echo "built executable has dynamic dependencies" >&2
    exit 1
fi
if [[ $("$binary" internal swiftpm version) != "$version" ]]; then
    echo "embedded SwiftPM version differs from $version" >&2
    exit 1
fi
printf '%s\n' "$binary"
