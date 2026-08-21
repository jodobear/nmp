#!/usr/bin/env bash
set -euo pipefail

: "${ANDROID_SERIAL:?caller must supply ANDROID_SERIAL}"
root=$(cd "$(dirname "$0")/../.." && pwd)
host_bin="$root/testing/android-acquisition/target/debug/nmp-relay-lab"
device_bin="$root/testing/android-acquisition/target/x86_64-linux-android/release/device"
remote=/data/local/tmp/nmp-acquisition-156
redb_store=/data/local/tmp/nmp-acquisition-156-redb.redb
lock_store=/data/local/tmp/nmp-acquisition-156-lock.redb
nmp_store=/data/local/tmp/nmp-acquisition-156-store.redb
engine_store=/data/local/tmp/nmp-acquisition-156-engine.redb
lab_pid=''

cleanup() {
  if [[ -n "$lab_pid" ]]; then kill "$lab_pid" 2>/dev/null || true; wait "$lab_pid" 2>/dev/null || true; fi
  adb -s "$ANDROID_SERIAL" reverse --remove tcp:7001 2>/dev/null || true
  adb -s "$ANDROID_SERIAL" shell rm -f "$remote" 2>/dev/null || true
  adb -s "$ANDROID_SERIAL" shell rm -f "$redb_store" "$lock_store" "$nmp_store" "$engine_store" 2>/dev/null || true
  rm -f "$root/testing/android-acquisition/.relay.out"
}
trap cleanup EXIT

"$host_bin" >"$root/testing/android-acquisition/.relay.out" 2>&1 &
lab_pid=$!
for _ in $(seq 1 40); do
  grep -qx RELAY_READY "$root/testing/android-acquisition/.relay.out" && break
  sleep 0.1
done
grep -qx RELAY_READY "$root/testing/android-acquisition/.relay.out"
abi=$(adb -s "$ANDROID_SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r')
if [[ "$abi" != x86_64 ]]; then
  printf '%s\n' 'unsupported device ABI' >&2
  exit 2
fi
adb -s "$ANDROID_SERIAL" reverse tcp:7001 tcp:7001
adb -s "$ANDROID_SERIAL" shell rm -f "$redb_store" "$lock_store" "$nmp_store" "$engine_store"
adb -s "$ANDROID_SERIAL" push "$device_bin" "$remote" >/dev/null
adb -s "$ANDROID_SERIAL" shell chmod 700 "$remote"
adb -s "$ANDROID_SERIAL" shell "$remote"
for _ in $(seq 1 100); do
  grep -qx RELAY_SERVED "$root/testing/android-acquisition/.relay.out" && exit 0
  kill -0 "$lab_pid" 2>/dev/null || exit 1
  sleep 0.05
done
exit 1
