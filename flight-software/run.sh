#!/usr/bin/env bash
# Runs the flight software alone: ./run.sh cfs or ./run.sh fprime. Downloads and
# builds it the first time. ./demo.sh starts FirstBeep with it.
set -euo pipefail
cd "$(dirname "$0")"
build=${FIRSTBEEP_BUILD:-$PWD/build}
case "${1:-}" in
  cfs)
    [ -x "$build/cfs/exe/cpu1/core-cpu1" ] || cfs/build.sh
    cd "$build/cfs/exe/cpu1"
    exec ./core-cpu1
    ;;
  fprime)
    [ -x "$build/fprime/bin/Linux/Target" ] || fprime/build.sh
    exec "$build/fprime/bin/Linux/Target"
    ;;
  *)
    echo "Usage: ./run.sh cfs | fprime"
    exit 2
    ;;
esac
