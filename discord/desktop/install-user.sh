#!/bin/sh
# Install the native hooks and launcher for the current user, without root.
#
# The pacman package is the normal install. This copy is for testing: it
# expects the Discord Phoenix app tree at /opt/discord-phoenix (from the
# package) and leaves that tree and the system package alone.
set -eu
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
prefix="${HOME}/.local"
libdir="${prefix}/lib/discord-phoenix"
sharedir="${prefix}/share/discord-phoenix"

mkdir -p "${libdir}/layers" "${prefix}/bin" "${prefix}/share/applications"
install -m755 "${here}/native/libphoenix.so" "${libdir}/libphoenix.so"
install -m755 "${here}/layer/libsleepy_hide.so" "${libdir}/layers/libsleepy_hide.so"
sed "s#/usr/lib/discord-phoenix/layers/libsleepy_hide.so#${libdir}/layers/libsleepy_hide.so#" \
  "${here}/layer/VK_LAYER_sleepy_hide.json" > "${libdir}/layers/VK_LAYER_sleepy_hide.json"
install -m755 "${here}/native/quietctl.py" "${prefix}/bin/discord-phoenix-quiet"
sed "s#prefix=\"\${PHOENIX_PREFIX:-/usr}\"#prefix=\"\${PHOENIX_PREFIX:-${prefix}}\"#" \
  "${here}/arch/discord-phoenix.sh" > "${prefix}/bin/discord-phoenix"
chmod 755 "${prefix}/bin/discord-phoenix"

sed -e "s#^Exec=.*#Exec=env PHOENIX_PREFIX=${prefix} ${prefix}/bin/discord-phoenix %U#" \
  "${here}/arch/discord-phoenix.desktop" > "${prefix}/share/applications/discord-phoenix.desktop"

echo "Installed the user copy in ${prefix}."
echo "Start it from the app menu or run: ${prefix}/bin/discord-phoenix"
echo "Toggles: ${prefix}/bin/discord-phoenix-quiet list"
