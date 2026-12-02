#!/bin/sh
# Install the native hooks and the current Phoenix launcher for this user,
# without root. Use only the current extracted AppImage tree.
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

data_home="${XDG_DATA_HOME:-${prefix}/share}"
case "$data_home" in
  /*) ;;
  *) echo "unsafe XDG_DATA_HOME: not absolute" >&2; exit 1 ;;
esac
case "$data_home" in
  *[!A-Za-z0-9._/-]*) echo "unsafe XDG_DATA_HOME: special characters" >&2; exit 1 ;;
esac
uid=$(id -u)
# Check existing path components before creating or writing through them.
for dir in "$HOME" "$prefix" "$prefix/lib" "$libdir" "$prefix/bin" \
           "$data_home" "$data_home/applications" "$data_home/icons" \
           "$data_home/icons/hicolor" "$data_home/icons/hicolor/256x256" \
           "$data_home/icons/hicolor/256x256/apps"; do
  if [ -L "$dir" ] || { [ -e "$dir" ] &&
       { [ ! -d "$dir" ] || [ "$(stat -c %u -- "$dir")" != "$uid" ] ||
         [ -n "$(find "$dir" -maxdepth 0 -perm /022 -print)" ]; }; }; then
    printf 'Unsafe install directory: %s\n' "$dir" >&2
    exit 1
  fi
done
# Set a mode only when creating a directory; an existing one keeps its mode.
ensure_dir() {
  [ -d "$1" ] || install -d -m "$2" -- "$1"
}
ensure_dir "${libdir}" 0700
ensure_dir "${prefix}/bin" 0755
ensure_dir "${data_home}/applications" 0755
ensure_dir "${data_home}/icons/hicolor/256x256/apps" 0755

tmp=
trap '[ -z "$tmp" ] || rm -f -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM

# Rename so a running client keeps the old inode mapped.
install_atomic() {
  src=$1
  dest=$2
  mode=$3
  tmp=$(mktemp "${dest}.XXXXXX")
  install -m"${mode}" -- "${src}" "${tmp}"
  mv -fT -- "${tmp}" "${dest}"
  tmp=
}

# Refuse a truncated or wrong-architecture loader before replacing the
# installed one. The header must be 64-bit little-endian ELF, a shared object
# (ET_DYN), with e_machine 0x3e for x86-64.
loader_elf=$(od -An -tx1 -N20 -- "${here}/native/libphoenix.so" 2>/dev/null | tr -d ' \n')
case "$loader_elf" in
  7f454c4602010100*03003e00) ;;
  *) echo "not an x86-64 shared ELF loader: ${here}/native/libphoenix.so" >&2; exit 1 ;;
esac
install_atomic "${here}/native/libphoenix.so" "${libdir}/libphoenix.so" 755
install_atomic "${here}/native/quiet-locators.json" \
  "${libdir}/quiet-locators.json" 600
install_atomic "${here}/native/quietctl.py" "${prefix}/bin/discord-phoenix-quiet" 755
install_atomic "${here}/arch/discord-phoenix.png" \
  "${data_home}/icons/hicolor/256x256/apps/discord-phoenix.png" 644

tmp=$(mktemp "${prefix}/bin/discord-phoenix.XXXXXX")
sed "s#__ROOT__#${root}#" "${here}/arch/discord-phoenix.sh" > "${tmp}"
chmod 755 "${tmp}"
mv -fT -- "${tmp}" "${prefix}/bin/discord-phoenix"
tmp=

tmp=$(mktemp "${data_home}/applications/discord-phoenix.XXXXXX")
sed "s#^Exec=.*#Exec=${prefix}/bin/discord-phoenix %U#" \
  "${here}/arch/discord-phoenix.desktop" > "${tmp}"
chmod 644 "${tmp}"
mv -fT -- "${tmp}" "${data_home}/applications/discord-phoenix.desktop"
tmp=

echo "Installed Phoenix in ${prefix}."
echo "Start it from the app menu or run: ${prefix}/bin/discord-phoenix"
echo "Toggles: ${prefix}/bin/discord-phoenix-quiet list"
