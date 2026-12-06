# Desktop Orb hiding, December 4, 2026

## What changed

`declutter.orbs` now has its own hot-path flag instead of sharing the
`promoRows` row flag. The flag is bit 10 in `config::Flags`, set from
`declutter.orbs` and refreshed by the existing config watcher.

`divhide` matches Orb ids by these prefixes:

- `orb-`, `orb_` (Orb Void stage, terms, volume, tally, wallet)
- `orbs-`, `orbs_` (balance and pill views)
- `balance-orb`, `balance_orb` (workspace balance loop)
- `xgp-orb`, `nitro-orb`, `pdp-orb` (store and marketing art)
- `account-orb`, `account-orbs`, `acct-orb`, `acct-orbs`, `profile-orb`
  (account and profile pop-out rows and badges)
- `virtual-currency`, `virtual_currency`

`promoRows` still hides the same set because `is_row` shares the matcher.
Ids such as `orbit-card` and `absorb` are not matched.

## Data and network

- `filters/declutter.rs` adds `virtual_currency`, `virtual_currency_balance`,
  `orb_void`, `orbs_arcade`, `orb_wallet`, `orb_pending_balance`,
  `orb_quantity`, `orb_reward` and their camelCase variants to `ORB_KEYS`.
- The gateway prefilter recognizes `virtual_currency` and `virtualCurrency`,
  so payloads carrying them are parsed and the keys removed.
- The request blocklist drops `/orb-void`, `/orb_void`, `/orb-wallet`, and
  `/orb_wallet`; `/orbs` and `/virtual-currency` were already blocked.

## Validation

- `cargo test -p sleepy-quiet`: 66 passed, 0 failed, 1 ignored. New tests cover the Orb
  flag, the id matcher and its `orbit`/`absorb` negatives, the extra account
  keys, and the gateway marker.
- `cargo clippy -p sleepy-quiet --all-targets -- -D warnings`: clean.
- Release hook/sigs tests: 14 passed; `sigscan check` reports the same five
  known misses.
- Sandbox `--help` logs the style-default hook and prepares normally.
- Loader **1,196,768 bytes**, SHA-256
  `38b384be6644e160d7ab528e1cf91753904371d4d3b2fae9a676626412a099b0`.
  It is installed; the running client maps `980c1047…` until its next
  restart. The intermediate `c0003d1a…` build added the first Orb prefixes;
  `0bf01d4c…` added the account and profile pop-out ids; `dea4e567…` added
  the badge changes; `594321d8…` added the account-menu Edit Profile hide;
  `980c1047…` added the first account-menu separator hook (later removed),
  the AVX-512 gateway prefilter and the refreshed locator seed; `10aa4cd6…` packed the string
  lists.

## Risk

The `orb-`/`orb_` prefixes are deliberately limited to a separator after the
word, so ordinary ids that contain "orb" are untouched. A future Orb surface
whose id does not start with one of these prefixes still needs a matcher
entry. The live visual check is pending; the existing `declutter.orbs`
setting can turn the new flag off.
