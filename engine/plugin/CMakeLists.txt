# MySup's plugin, built outside the server's source tree against the
# server's development package: find_package(mariadb-plugin), which
# MariaDB ships from 11.4.14, 11.8.10 and 12.3.4.
#
#   cmake -S plugin -B build -DCMAKE_BUILD_TYPE=RelWithDebInfo \
#         -DCMAKE_PREFIX_PATH=<where the development package is>/usr \
#         -DMYSUP_CORE=<core>/target/release/libmysup_core.a
#
# build.sh does both halves.
cmake_minimum_required(VERSION 3.16)
project(mysup_plugin CXX C)

find_package(mariadb-plugin REQUIRED)

set(MYSUP_CORE "" CACHE FILEPATH "libmysup_core.a, the Rust half, built by cargo")
if(NOT EXISTS "${MYSUP_CORE}")
  message(FATAL_ERROR "MYSUP_CORE is not a file: build engine/core first")
endif()

include_directories(${CMAKE_CURRENT_SOURCE_DIR}/../core/include)
set(CMAKE_CXX_STANDARD 17)

# The libraries after the core are what Rust's standard library asks of
# the platform (`cargo rustc -- --print native-static-libs`).
MARIADB_ADD_PLUGIN(mysup ha_mysup.cc binlog.cc
  STORAGE_ENGINE MODULE_ONLY
  VERSION 0.1
  AUTHOR "The MySup authors"
  DESCRIPTION "A storage engine built on supdb"
  LINK_LIBRARIES ${MYSUP_CORE} gcc_s util rt pthread m dl c)

# Frame pointers, as the server's own build keeps them (its debug
# information names -fno-omit-frame-pointer -mno-omit-leaf-frame-pointer):
# `perf record -g` walks them, and a stack that passes through a handler
# call built without them stops there.
target_compile_options(mysup PRIVATE
  -fno-omit-frame-pointer -mno-omit-leaf-frame-pointer)
