# Desktop build expiry — 2026-11-30

Phoenix Alpha builds stop connecting and block on "Build expired" 14 days
after their build stamp. The 2334 binary contains `build_expiry` paths, the
`Build expired` label and the 14- and 7-day constants, so the killswitch is
present in the shipped tree even though it has not fired yet.

## Signature

The state function reads the release channel and returns a tag every consumer
uses. On 2334 it starts at `0x1a1b5fe0`:

| Bytes | Meaning |
| --- | --- |
| `80 7F 11 00` | `cmp byte [rdi+0x11], 0` (channel check) |
| `74 03` | skip the next return when the byte is zero |
| `31 C0 C3` | `xor eax, eax; ret` — the "not expiring" tail at `+6` |
| `0F B6 4F 12` | load the release channel at `+0x12` |
| `B8 E8 03 00 00` | `mov eax, 1000` |
| `48 F7 67 08` | `mul qword [rdi+8]` (build stamp seconds) |
| `48 05 00 08 19 48` | `add rax, 1209600000` (14 days in ms) |
| `48 3D 00 84 0C 24` | `cmp rax, 604800000` (7 days in ms) |

`phoenix_sigs::desktop::build_expiry` scans for the entry check with a
wildcard ModRM byte, requires the function to hold both constants and the
stamp multiply, and returns the state and its tail. `expiry::install` copies
the tail over the entry, so the function returns zero on every path. The
function's own tail is used, so the rewrite reads nothing relative to where it
runs and keeps the ABI.

## Validation

- The locator found state `0x1a1b5fe0`, tail `0x1a1b5fe6`, length 3 on the
  2334 image. `build_expiry_ok` rechecks the entry shape and tail from the
  cache.
- An isolated start with the new loader logged `build expiry: off @
  0x55595b9e5fe0` and completed prepare. The warm stage costs about 115 µs.
- `SLEEPY_NO_EXPIRY=1` leaves the shipped check in place.

## Residual

The logged-in expiry screen was not exercised. If a later Phoenix build
changes the state function, the locator logs a warning and leaves the check
alone rather than patching an unverified function.
