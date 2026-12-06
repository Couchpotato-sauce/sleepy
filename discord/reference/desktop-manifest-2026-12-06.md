# Desktop development manifest check, December 6, 2026

## Result

A newer Phoenix development build exists, and it is now the installed tree.
The loader supports the new build only for the access gate and build expiry;
the feature recipes are still 2498-only, so the client otherwise runs stock
until the port lands. Port the remaining locators and patch bytes before
enabling any feature hook on the new build.

## Endpoint and inputs

The check used
`https://updates.discord.com/distributions/phoenix/manifests/latest?channel=development&platform=linux&arch=x64`.
The response is a brotli-compressed manifest; the full distro is a brotli
archive of a tar. The manifest reported:

| Field | Installed 2498 | Development latest |
| --- | --- | --- |
| Host version | 2.0.1 | 2.0.100825 |
| Package size | 349,559,900 | 346,244,916 |
| Package SHA-256 | `1c12ce8e…` | `0d7c2f8b…` |
| App version | `0.1.0-dev.20261202182935.gd033504` | `0.1.0-dev.20261206022811.g66c2368` |
| GNU build ID | `d4213d3f6d595e3b8798256a4025d5789dfa1351` | `d63169eff12bb3b2d558d431230859ba1d5391a4` |
| `bin/discord-phoenix` bytes | 467,412,408 | 414,224,112 |
| `bin/discord-phoenix` SHA-256 | `92f52aaf…` | `8eccb060f0b9751f2d7f814481c3661d9c30c1acd33c973aecde1b84ad7771df` |

The new build is dated December 6 at 02:28 and shrinks the executable by
about 53 MB. The distro tar also carries a new `delta_manifest.json` and
`discord-packaging.json`; the executable hash in the delta manifest matches
the extracted file.

## Why the upgrade waits

`prepare()` returns unless the image is the exact 2498 build, and the shipped
patches check the build ID before writing. The new build ID is
`d63169ef…`, not `d4213d3f…`. A port needs new locators, patch-site bytes and
a regenerated seed; installing the app first would make the loader log
`unsupported Phoenix build` and leave the client stock.

The downloaded tree is staged at `discord/build/desktop-100825-dl/` for that
work. No installed file, package or running process was changed.
