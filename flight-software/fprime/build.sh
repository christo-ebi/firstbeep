#!/usr/bin/env bash
# Builds the PUS apps and the F´ deployment. The tools of F´ go into a Python
# environment of their own.
set -euo pipefail
cd "$(dirname "$0")/.."
export FIRSTBEEP_TARGETS=$PWD FIRSTBEEP_BUILD=${FIRSTBEEP_BUILD:-$PWD/build}
tools=$FIRSTBEEP_BUILD/fprime-venv
build=$FIRSTBEEP_BUILD/fprime

./fetch.sh fprime
pus/build.sh

if [ ! -x "$tools/bin/fpp-to-cpp" ]; then
  echo "Getting the tools of F´"
  /usr/bin/python3 -m venv "$tools"
  "$tools/bin/pip" install --quiet fprime-tools==4.4.0 fprime-fpp==3.4.0 fprime-jre==25.0.4.1.1
fi
export PATH=$tools/bin:$PATH VIRTUAL_ENV=$tools

mkdir -p "$build"
echo "Building F´. This takes some minutes"
cmake -S fprime -B "$build" -DCMAKE_BUILD_TYPE=Release -DFPRIME_ENABLE_FRAMEWORK_UTS=OFF \
  -DFPRIME_ENABLE_AUTOCODER_UTS=OFF > "$build/configure.log" 2>&1 || { tail -30 "$build/configure.log"; exit 1; }
make -C "$build" -j"$(nproc)" Target > "$build/make.log" 2>&1 ||
  { grep -A8 -E "error:|\*\*\* " "$build/make.log" | head -40; exit 1; }
find "$build" -name "Target" -type f -perm -u+x | head -1
find "$build" -name "*Dictionary.json" | head -1
