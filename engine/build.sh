#!/bin/sh
# Build MySup: the Rust core, then the plugin against a server's
# development package.
#
#   sh engine/build.sh DEV [OUT]
#
# DEV  where MariaDB's libmariadb-dev is: / if it is installed, or the
#      directory it was unpacked into with `dpkg-deb -x`. 12.3.4 or later.
# OUT  the build directory, engine/build by default. ha_mysup.so lands in it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dev=${1:?usage: build.sh DEV [OUT]}
out=${2:-$here/build}

(cd "$here/core" && cargo build --release)
cmake -S "$here/plugin" -B "$out" -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
      -DCMAKE_PREFIX_PATH="${dev%/}/usr" \
      -DMYSUP_CORE="$here/core/target/release/libmysup_core.a"
cmake --build "$out"
ls -l "$out/ha_mysup.so"
