#!/usr/bin/env bash
# Shows FirstBeep with real flight software, all on this computer. Downloads and
# builds whatever is missing, which takes some minutes the first time.
#
#   ./demo.sh cfs-pus       NASA's cFS with twelve ECSS PUS apps. Start with this
#   ./demo.sh cfs           NASA's cFS with its own packets
#   ./demo.sh fprime        NASA's F´ with its own packets
#   ./demo.sh fprime-pus    F´ with two ECSS PUS apps
#   ./demo.sh stop
set -euo pipefail
cd "$(dirname "$0")"
service=firstbeep-flight-software
firstbeep=${FIRSTBEEP:-$(command -v firstbeep || echo "$HOME/.local/bin/firstbeep")}

stop() {
  [ ! -x "$firstbeep" ] || "$firstbeep" down
  systemctl --user stop $service 2> /dev/null || true
}

mission=${1:-}
case "$mission" in
  cfs | cfs-pus) software=cfs ;;
  fprime | fprime-pus) software=fprime ;;
  stop)
    stop
    echo "Stopped. The recordings are kept"
    exit
    ;;
  *)
    sed -n '2,/^set/{/^#/s/^# \{0,1\}//p}' "$0"
    exit 2
    ;;
esac

if systemctl --user --quiet is-active $service firstbeep-recorder firstbeep-server; then
  echo "FirstBeep or the flight software is running already. End it with: $0 stop"
  exit 1
fi
build=${FIRSTBEEP_BUILD:-$PWD/build}
case $software in
  cfs) [ -x "$build/cfs/exe/cpu1/core-cpu1" ] || cfs/build.sh ;;
  fprime) [ -x "$build/fprime/bin/Linux/Target" ] || fprime/build.sh ;;
esac
if [ ! -x "$firstbeep" ]; then
  echo "Building FirstBeep"
  ../install.sh
fi

systemd-run --user --quiet --collect --unit $service --setenv=FIRSTBEEP_BUILD="$build" "$PWD/run.sh" $software
"$firstbeep" up "../missions/$mission" || { stop; exit 1; }
echo "End it with: $0 stop"
