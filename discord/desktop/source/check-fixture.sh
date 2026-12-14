#!/bin/sh
# Validate a supported Linux Phoenix fixture against its known locator gaps.
set -eu
if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
  printf '%s\n' 'Usage: check-fixture.sh <extracted Phoenix 2.0.101605 ELF>' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
scanner="$here/target/release/sigscan"
if [ ! -x "$scanner" ]; then
  printf '%s\n' 'Build the release sigscan before checking the fixture.' >&2
  exit 2
fi
build_id=$(readelf -n -- "$1" 2>/dev/null | sed -n 's/.*Build ID: //p' | head -n 1)
case "$build_id" in
  6a356f29084ed79fc59e8de9bb04c21143e7be72)
    target=101605
    expected='emoji check
message body
message context menu
native text fields
wayland frame'
    ;;
  *)
    printf '%s\n' 'The fixture is not a supported Phoenix build.' >&2
    exit 2
    ;;
esac

status=0
result=$(LC_ALL=C "$scanner" "$1" check 2>&1) || status=$?
printf '%s\n' "$result"
misses=$(printf '%s\n' "$result" | grep '^MISS  ' | cut -c 7-26 | sed 's/ *$//' | LC_ALL=C sort)
missed=$(printf '%s\n' "$expected" | wc -l | tr -d ' ')
case "$target" in
  101605)
    required='^ok    access gate '
    extra_required='^ok    build expiry '
    extra_required_b='^ok    gateway registry '
    ;;
esac
if [ "$status" -ne 1 ] || [ "$misses" != "$expected" ] ||
   ! printf '%s\n' "$result" | grep -q "$required" ||
   ! printf '%s\n' "$result" | grep -q "$extra_required" ||
   ! printf '%s\n' "$result" | grep -q "$extra_required_b" ||
   ! printf '%s\n' "$result" | grep -q '^ok    server tags .*Friends .*Tag list detail .*DM row .*DM header tag .*User tag record .*ClanTag render .*Message badge .*Message preview tag .*Reply preview tag' ||
   ! printf '%s\n' "$result" | grep -q '^ok    http transport ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    host allocator ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    settings section ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    gpui settings layout ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    pending counts ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    relationship counts ' ||
   ! printf '%s\n' "$result" | grep -q '^ok    store persist ' ||
   ! printf '%s\n' "$result" | grep -qx "Error: $missed locators missed this build"; then
  printf '%s\n' "Unexpected Linux 101605 fixture result." >&2
  exit 1
fi
printf '%s\n' "Linux $target fixture: all required locators passed; $missed known misses."
