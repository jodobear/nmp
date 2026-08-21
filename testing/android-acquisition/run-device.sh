#!/usr/bin/env bash
set -euo pipefail

: "${ANDROID_SERIAL:?caller must supply ANDROID_SERIAL}"
root=$(cd "$(dirname "$0")/../.." && pwd)
host_bin="$root/testing/android-acquisition/target/debug/nmp-relay-lab"
device_bin="$root/testing/android-acquisition/target/x86_64-linux-android/release/device"
run_id="nmp-acquisition-156-$(date -u +%s%N)-$$"
[[ "$run_id" =~ ^[A-Za-z0-9._-]+$ ]] || exit 2
remote_dir="/data/local/tmp/$run_id"
remote_bin="$remote_dir/device"
redb_store="$remote_dir/redb.redb"
lock_store="$remote_dir/lock.redb"
nmp_store="$remote_dir/store.redb"
engine_store="$remote_dir/engine.redb"
relay_out=$(mktemp "/tmp/${run_id}.relay.XXXXXX")
lab_pid=''
reverse_owned=0
remote_owned=0

reverse_list() {
  adb -s "$ANDROID_SERIAL" reverse --list
}

has_7001_collision() {
  local inventory=$1 row
  local -a fields
  while IFS= read -r row; do
    [[ -z "$row" ]] && continue
    read -r -a fields <<<"$row"
    [[ ${#fields[@]} -eq 3 ]] || return 0
    if [[ "${fields[1]}" == tcp:7001 || "${fields[2]}" == tcp:7001 ]]; then
      return 0
    fi
  done <<<"$inventory"
  return 1
}

has_exact_owned_reverse() {
  local inventory=$1 row count=0
  local -a fields
  while IFS= read -r row; do
    [[ -z "$row" ]] && continue
    read -r -a fields <<<"$row"
    [[ ${#fields[@]} -eq 3 ]] || return 1
    if [[ "${fields[1]}" == tcp:7001 || "${fields[2]}" == tcp:7001 ]]; then
      [[ "${fields[1]}" == tcp:7001 && "${fields[2]}" == tcp:7001 ]] || return 1
      ((count += 1))
    fi
  done <<<"$inventory"
  [[ $count -eq 1 ]]
}

# shellcheck disable=SC2329 # invoked by the EXIT trap
cleanup() {
  local status=$? cleanup_failed=0 inventory
  trap - EXIT
  if [[ -n "$lab_pid" ]]; then
    if kill -0 "$lab_pid" 2>/dev/null; then
      kill -- "-$lab_pid" 2>/dev/null || cleanup_failed=1
    fi
    wait "$lab_pid" 2>/dev/null || true
  fi
  if [[ $reverse_owned -eq 1 ]]; then
    adb -s "$ANDROID_SERIAL" reverse --remove tcp:7001 >/dev/null 2>&1 || cleanup_failed=1
    if inventory=$(reverse_list 2>/dev/null); then
      has_7001_collision "$inventory" && cleanup_failed=1
    else
      cleanup_failed=1
    fi
  fi
  if [[ $remote_owned -eq 1 ]]; then
    adb -s "$ANDROID_SERIAL" shell rm -rf -- "$remote_dir" >/dev/null 2>&1 || cleanup_failed=1
    adb -s "$ANDROID_SERIAL" shell test ! -e "$remote_dir" >/dev/null 2>&1 || cleanup_failed=1
  fi
  rm -f "$relay_out"
  if [[ $cleanup_failed -ne 0 ]]; then
    printf '%s\n' 'RESULT=FAIL stage=CLEANUP' >&2
    [[ $status -ne 0 ]] || status=1
  fi
  exit "$status"
}
trap cleanup EXIT

cargo build \
  --manifest-path "$root/testing/android-acquisition/Cargo.toml" \
  --locked \
  --offline \
  --features host-lab \
  --bin nmp-relay-lab

abi=$(adb -s "$ANDROID_SERIAL" shell getprop ro.product.cpu.abi | tr -d '\r')
if [[ "$abi" != x86_64 ]]; then
  printf '%s\n' 'unsupported device ABI' >&2
  exit 2
fi

inventory=$(reverse_list)
if has_7001_collision "$inventory"; then
  printf '%s\n' 'tcp:7001 reverse collision' >&2
  exit 2
fi
adb -s "$ANDROID_SERIAL" reverse tcp:7001 tcp:7001
inventory=$(reverse_list)
if ! has_exact_owned_reverse "$inventory"; then
  provisional_cleanup=0
  adb -s "$ANDROID_SERIAL" reverse --remove tcp:7001 >/dev/null 2>&1 || provisional_cleanup=1
  if inventory=$(reverse_list 2>/dev/null); then
    has_7001_collision "$inventory" && provisional_cleanup=1
  else
    provisional_cleanup=1
  fi
  if [[ $provisional_cleanup -ne 0 ]]; then
    printf '%s\n' 'RESULT=FAIL stage=CLEANUP' >&2
  fi
  printf '%s\n' 'tcp:7001 reverse verification failed' >&2
  exit 2
fi
reverse_owned=1

if adb -s "$ANDROID_SERIAL" shell test -e "$remote_dir"; then
  printf '%s\n' 'run namespace collision' >&2
  exit 2
fi
adb -s "$ANDROID_SERIAL" shell mkdir "$remote_dir"
adb -s "$ANDROID_SERIAL" shell test -d "$remote_dir"
remote_owned=1

setsid "$host_bin" >"$relay_out" 2>&1 &
lab_pid=$!
for _ in $(seq 1 40); do
  grep -qx RELAY_READY "$relay_out" && break
  kill -0 "$lab_pid" 2>/dev/null || break
  sleep 0.1
done
grep -qx RELAY_READY "$relay_out"

adb -s "$ANDROID_SERIAL" push "$device_bin" "$remote_bin" >/dev/null
adb -s "$ANDROID_SERIAL" shell chmod 700 "$remote_bin"
set +e
device_out=$(adb -s "$ANDROID_SERIAL" shell "$remote_bin" \
  "$redb_store" "$lock_store" "$nmp_store" "$engine_store" | tr -d '\r')
device_status=$?
set -e
printf '%s\n' "$device_out"
[[ $device_status -eq 0 ]]
grep -qx 'RESULT=PASS' <<<"$device_out"

for _ in $(seq 1 100); do
  grep -qx RELAY_SERVED "$relay_out" && exit 0
  kill -0 "$lab_pid" 2>/dev/null || exit 1
  sleep 0.05
done
exit 1
