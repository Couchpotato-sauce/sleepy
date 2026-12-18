#!/bin/sh
# Validate a supported Linux Phoenix desktop fixture against its known gaps.
set -eu
if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
  printf '%s\n' 'Usage: check-fixture.sh <extracted Phoenix ELF>' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
scanner="$here/target/release/sigscan"
if [ ! -x "$scanner" ]; then
  printf '%s\n' 'Build the release sigscan before checking the fixture.' >&2
  exit 2
fi
target_conf="$here/../target.conf"
if [ ! -f "$target_conf" ]; then
  printf '%s\n' 'target.conf is missing.' >&2
  exit 2
fi
expected_build_id=$(sed -n 's/^BUILD_ID=//p' "$target_conf" | head -n 1)
if [ -z "$expected_build_id" ]; then
  printf '%s\n' 'target.conf has no BUILD_ID.' >&2
  exit 2
fi
build_id=$(readelf -n -- "$1" 2>/dev/null | sed -n 's/.*Build ID: //p' | head -n 1)
if [ "$build_id" != "$expected_build_id" ]; then
  printf '%s\n' 'The fixture is not the current desktop target.' >&2
  exit 2
fi
expected='emoji check
message body
message context menu
native text fields
wayland frame'
target=desktop

status=0
result=$(LC_ALL=C "$scanner" "$1" check 2>&1) || status=$?
printf '%s\n' "$result"
misses=$(printf '%s\n' "$result" | grep '^MISS  ' | cut -c 7-26 | sed 's/ *$//' | LC_ALL=C sort)
missed=$(printf '%s\n' "$expected" | wc -l | tr -d ' ')
required='^ok    access gate '
extra_required='^ok    build expiry '
extra_required_b='^ok    gateway registry '
if [ "$status" -ne 1 ] || [ "$misses" != "$expected" ] ||
   ! printf '%s\n' "$result" | grep -q "$required" ||
   ! printf '%s\n' "$result" | grep -q "$extra_required" ||
   ! printf '%s\n' "$result" | grep -q "$extra_required_b" ||
   ! printf '%s\n' "$result" | grep -q '^ok    server tags .*Friends .*Tag list detail .*DM row .*DM header tag .*User tag record .*ClanTag render .*Message badge .*Message preview tag .*Reply preview tag .*Reply tag resolve .*Native message tag .*Native message tag slot' ||
   ! printf '%s\n' "$result" | grep -q '^ok    http transport ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    host allocator ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    settings section ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    gpui settings layout ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    pending counts ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    relationship counts ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    store persist ' ||
   ! printf '%s\n' "$result" | grep -qx "Error: $missed locators missed this build"; then
  printf '%s\n' "Unexpected Linux $target fixture result." >&2
  exit 1
fi
printf '%s\n' "Linux $target fixture: all required locators passed; $missed known misses."
