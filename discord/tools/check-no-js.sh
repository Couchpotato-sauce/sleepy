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
# A statically linked host has no telltale file name. Look for its engine
# symbols in every shipped library.
engine=$(
  printf '%s\n' "$listing" | grep -E '\.so$' | while IFS= read -r entry; do
    if unzip -p "$apk" "$entry" 2>/dev/null |
       grep -aEiq 'quickjs|rquickjs|JS_NewRuntime|JS_NewContext|JS_Eval'; then
      printf '%s\n' "$entry"
      break
    fi
  done
)
if [ -n "$engine" ]; then
  echo "JavaScript engine symbols found in $engine" >&2
  exit 1
fi
echo "no Sleepy JavaScript host or plugin files in $apk"
