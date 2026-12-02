#!/bin/sh
# Validate the required Linux 2334 fixture, including its known locator misses.
set -eu
if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
  printf '%s\n' 'Usage: check-fixture.sh <extracted Phoenix 2334 ELF>' >&2
  exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
scanner="$here/target/release/sigscan"
if [ ! -x "$scanner" ]; then
  printf '%s\n' 'Build the release sigscan before checking the fixture.' >&2
  exit 2
fi

status=0
result=$(LC_ALL=C "$scanner" "$1" check 2>&1) || status=$?
printf '%s\n' "$result"
misses=$(printf '%s\n' "$result" | grep '^MISS  ' | cut -c 7-26 | sed 's/ *$//' | LC_ALL=C sort)
expected='message body
message context menu
native text fields
settings label
wayland frame'
if [ "$status" -ne 1 ] || [ "$misses" != "$expected" ] ||
   ! printf '%s\n' "$result" | grep -Eq '^ok    reaction images .* \(menu-only PNG\); quick strip 0x[0-9a-f]+, Add Reaction 0x[0-9a-f]+ and 0x[0-9a-f]+$' ||
   ! printf '%s\n' "$result" | grep -q '^ok    server tags .*Friends .*Direct Messages .*Tag list .*Tag list detail .*Clan tag list .*Clan tag detail .*Clan tag GPUI .*Friends row tag .*DM row tag .*DM row .*DM header tag .*User tag record ' ||
   ! printf '%s\n' "$result" | grep -qx 'Error: 5 locators missed this build'; then
  printf '%s\n' 'Unexpected Linux fixture result.' >&2
  exit 1
fi
printf '%s\n' 'Linux 2334 fixture: all required locators passed; five known misses.'
