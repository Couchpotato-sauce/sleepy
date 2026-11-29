#!/bin/sh
# Install the native hooks and the current Phoenix launcher for this user,
# without root. The extracted AppImage tree is the only app tree this install
# uses; the packaged 2233 build is kept for reference only.
set -eu
umask 077
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
prefix="${HOME}/.local"
# The prefix is substituted into sed expressions; keep it a plain path.
case "$prefix" in
  /*) ;;
  *) echo "unsafe HOME: $HOME" >&2; exit 1 ;;
esac
case "$prefix" in
  *[!A-Za-z0-9._/-]*) echo "unsafe HOME: $HOME" >&2; exit 1 ;;
esac
libdir="${prefix}/lib/discord-phoenix"
app_root="${here}/../build/desktop-current/root"

if [ ! -x "${app_root}/usr/bin/discord-phoenix" ]; then
  echo "missing the extracted Phoenix tree at ${app_root}" >&2
  exit 1
fi
root=$(cd "${app_root}" && pwd)
case "$root" in
  *[!A-Za-z0-9._/-]*) echo "unsafe app root: $root" >&2; exit 1 ;;
esac

install -d -m 0700 "${libdir}"
install -d -m 0755 "${prefix}/bin" "${prefix}/share/applications" \
  "${prefix}/share/icons/hicolor/256x256/apps"
[ "$(stat -c %u "${libdir}")" = "$(id -u)" ] || {
  echo "unsafe libdir: ${libdir}" >&2
  exit 1
}
[ "$(stat -c %u "${prefix}/bin")" = "$(id -u)" ] || {
  echo "unsafe bin dir: ${prefix}/bin" >&2
  exit 1
}

# Replace a file by rename so a running Discord keeps the old inode mapped.
# Overwriting the mapped loader in place would change the pages under it.
install_atomic() {
  src=$1
  dest=$2
  mode=$3
  tmp=$(mktemp "${dest}.XXXXXX")
  install -m"${mode}" "${src}" "${tmp}"
  mv -f "${tmp}" "${dest}"
}

install_atomic "${here}/native/libphoenix.so" "${libdir}/libphoenix.so" 755
install_atomic "${here}/native/quiet-locators.json" \
  "${libdir}/quiet-locators.json" 600
install_atomic "${here}/native/quietctl.py" "${prefix}/bin/discord-phoenix-quiet" 755
install_atomic "${here}/arch/discord-phoenix.png" \
  "${prefix}/share/icons/hicolor/256x256/apps/discord-phoenix.png" 644

tmp=$(mktemp "${prefix}/bin/discord-phoenix.XXXXXX")
sed "s#__ROOT__#${root}#" "${here}/arch/discord-phoenix.sh" > "${tmp}"
chmod 755 "${tmp}"
mv -f "${tmp}" "${prefix}/bin/discord-phoenix"

desktop_tmp=$(mktemp "${prefix}/share/applications/discord-phoenix.XXXXXX")
sed "s#^Exec=.*#Exec=${prefix}/bin/discord-phoenix %U#" \
  "${here}/arch/discord-phoenix.desktop" > "${desktop_tmp}"
chmod 644 "${desktop_tmp}"
mv -f "${desktop_tmp}" "${prefix}/share/applications/discord-phoenix.desktop"

echo "Installed Phoenix in ${prefix}."
echo "Start it from the app menu or run: ${prefix}/bin/discord-phoenix"
echo "Toggles: ${prefix}/bin/discord-phoenix-quiet list"
