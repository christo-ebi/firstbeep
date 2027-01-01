#!/usr/bin/env bash
# Builds the PUS apps, and cFS with the settings in firstbeep_defs on top of NASA's
# simple_defs. Nothing is written into NASA's folder.
set -euo pipefail
cd "$(dirname "$0")/.."
export FIRSTBEEP_TARGETS=$PWD FIRSTBEEP_BUILD=${FIRSTBEEP_BUILD:-$PWD/build}
export CFS_APP_PATH=$PWD/cfs/apps
build=$FIRSTBEEP_BUILD/cfs
source=$PWD/cfs/cFS
defs=$FIRSTBEEP_BUILD/firstbeep_defs

./fetch.sh cfs
pus/build.sh

rm -rf "$defs"
mkdir -p "$defs" "$build"
cp -r "$source"/simple_defs/. "$defs"
cp -r cfs/firstbeep_defs/. "$defs"
# The tables name messages of all apps.
for app in ci_lab to_lab sample_app; do
  echo "include_directories(\${MISSION_SOURCE_DIR}/apps/$app/fsw/inc)" >> "$defs/arch_build_custom.cmake"
done
# Settings from an earlier build would stay otherwise.
rm -f "$build/CMakeCache.txt"
echo "Building cFS. This takes a minute"
cmake -S "$source/cfe" -B "$build" -G "Unix Makefiles" -DMISSIONCONFIG=firstbeep -DMISSION_DEFS="$defs" \
  -DSIMULATION=native -DCMAKE_BUILD_TYPE=release -DENABLE_UNIT_TESTS=false -DCMAKE_INSTALL_PREFIX=/exe \
  > "$build/configure.log" 2>&1 || { tail -30 "$build/configure.log"; exit 1; }
DESTDIR=$build make -C "$build" -j"$(nproc)" mission-install > "$build/make.log" 2>&1 ||
  { grep -n -A8 "error:" "$build/make.log" | head -30; exit 1; }
echo "cFS is in $build/exe/cpu1"
