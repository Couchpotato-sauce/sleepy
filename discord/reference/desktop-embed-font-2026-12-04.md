# Desktop embed title layout with the system font, December 4, 2026

## Symptom

With **System font** on, a multi-line link embed drew its title runs out of
order: the first line held the start of the title, later words were painted at
a second horizontal origin, and a smaller run overlapped the second line.
Ordinary message text, the embed description below the title, and the rest of
the chat looked normal.

## Cause

The loader wrote the desktop family only after `Div::id` and
`TextBlock::new` returned. Both constructors can build and copy their text
styles before that write. The embed title is built from several text runs;
the copy kept the host family for measurement, while the live parent style
carried the desktop family for painting (or the reverse), so each run started
at an origin measured with the other family. The description is a single run,
and ordinary messages use styles that are written before their text is built,
so neither showed the fault.

`StyleRefinement::default` is the shared initializer that runs before those
copies. On 2498 it is `0xb114810` and writes the absent family tag `0xff` at
`StyleRefinement.text.font_family` (`+0x60`). Writing the family there makes
every default style carry one family before any child or text layout copies
it.

## Fix

- `font.rs` locates `StyleRefinement::default` with the 21-byte prologue
  `48 89 f8 0f 57 c0 0f 11 44 24 f0 c7 87 08 01 00 00 02 00 00 00`.
  The locator accepts one function whose entry starts at the hit and whose
  first `0x200` bytes contain `c6 47 <font_family> ff`, tying the hook to the
  same offset the style locator returned.
- The detour calls the original, then writes the family into the returned
  refinement. The `Div::id` and `TextBlock::new` writes stay as fallbacks for
  styles that never use the default constructor.
- A unit test checks that the search bytes and the hook pattern agree, so the
  two constants cannot drift apart.

## Validation

- `cargo test -p sleepy-quiet`: 63 passed, 0 failed.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- `cargo test --release -p phoenix-hook -p phoenix-sigs`: 14 passed.
- `build.sh`: release build and staged loader succeed.
- `sigscan check`: the same five known misses on 2498 (Wayland frame,
  settings label, message body, message context menu, native text fields).
- Sandbox `--help` runs under `bwrap` logged
  `system font: style default hooked @ 0x…4810` on every start. Six warm
  prepares measured **3.804 ms median** (3.763–20.402 ms), in line with the
  previous 3.81 ms.
- The embed fix alone was **1,204,752 bytes**, SHA-256
  `d0e82a400eb08404f64162acf22ef2c21f0928a48ed63e2411bedc390c40fe00`.
  The installed loader adds the Orb and badge hiding and the AVX-512
  prefilter and is **1,196,768 bytes**,
  SHA-256
  `38b384be6644e160d7ab528e1cf91753904371d4d3b2fae9a676626412a099b0`;
  see the [Orb note](desktop-orbs-2026-12-04.md),
  [badge note](desktop-profile-badges-2026-12-04.md) and
  [AVX-512 note](desktop-avx512-2026-12-04.md). The running client
  (`--secrets file`) mapped `980c1047…` at 22:17; `38b384be…` is installed
  and takes effect at the next restart.

## Risk

The default now sets an explicit family where the client previously left it
absent and inherited the host. That is the intent of the system-font switch,
but it can change settings rows and any surface that relied on host
inheritance. Emoji fallback and the embed visual check are still open; the
live client must be restarted to pick up a later loader build.
