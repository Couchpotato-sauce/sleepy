#!/bin/sh
# Fail when a built APK contains a Sleepy JavaScript host or plugin files.
set -eu
if [ $# -ne 1 ]; then
  echo "usage: check-no-js.sh <apk>" >&2
  exit 2
fi
apk=$1
[ -f "$apk" ] || { echo "missing $apk" >&2; exit 1; }

listing=$(unzip -Z1 "$apk")
if printf '%s\n' "$listing" | grep -Eiq '(^|/)(libplg\.js\.so|.*quickjs.*|.*rquickjs.*|.*\.(js|mjs|cjs))$'; then
  echo "JavaScript host or plugin file found in $apk" >&2
  printf '%s\n' "$listing" | grep -Ei '(^|/)(libplg\.js\.so|.*quickjs.*|.*rquickjs.*|.*\.(js|mjs|cjs))$' >&2
  exit 1
fi
if ! printf '%s\n' "$listing" | grep -q '^lib/arm64-v8a/libplg\.so$'; then
  echo "native sink lib/arm64-v8a/libplg.so is missing from $apk" >&2
  exit 1
fi
echo "no Sleepy JavaScript host or plugin files in $apk"
