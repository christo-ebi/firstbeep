#!/usr/bin/env bash
# Downloads what a part is built from, unless it is there: ./fetch.sh pus, cfs
# or fprime. These are git submodules, so this repository names their versions.
set -euo pipefail
cd "$(dirname "$0")"

get() { # the folder to look from, submodules
  local from=$1
  shift
  # A minus stands before those that are not there yet.
  local found
  found=$(git -C "$from" submodule status -- "$@")
  grep -q "^-" <<< "$found" || return 0
  echo "Downloading: $*"
  git -C "$from" submodule update --init --depth 1 --jobs 8 --quiet -- "$@"
}

case "${1:-}" in
  pus)
    get . pus/ecss-services pus/etl
    ;;
  cfs)
    get . cfs/cFS
    # Of NASA's parts only those that are used here.
    get cfs/cFS cfe osal psp apps/ci_lab apps/to_lab apps/sch_lab apps/sample_app libs/sample_lib \
      tools/elf2cfetbl tools/tblCRCTool tools/commandline-tools
    ;;
  fprime)
    get . fprime/fprime
    ;;
  *)
    echo "Usage: ./fetch.sh pus | cfs | fprime"
    exit 2
    ;;
esac
