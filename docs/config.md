# Config

Parsed by `Config::parse` in `src/config.rs`. Flat `key = value` lines; `#`
starts a comment (also after a value); blank lines are ignored.
**All keys are required.**

| Key | Type | Validation |
| --- | --- | --- |
| `device` | path | non-empty; wildcards `*` `?` only in the file name (see below) |
| `accel_profile` | `flat` \| `adaptive` \| `custom <step> <points...>` | `flat`/`adaptive` take no arguments; custom: step 0.001..=1000, 2..=256 points, each 0..=10000 (libinput's limits) |
| `speed` | float | -1.0..=1.0 |
| `dpi` | integer | > 0 |
| `virtual_name` | string | non-empty |

Errors are returned as `String`s and mention the line number
(`line 5: dpi: must be > 0`). Unknown, duplicate and missing keys are errors.

## Device path

Use a `/dev/input/by-id/` path: `eventN` numbers change between boots. The
file name may contain `*` and `?` because udev sometimes changes by-id names
(a `_5` suffix appeared on the author's mouse). `device::resolve` matches the
pattern against the directory on every connection attempt; with several
matches the first (sorted) one wins and a warning is logged.

## Adding a key

1. Add the field to `Config` and its name to `KEYS` in `config.rs`; add the
   parsing/validation branch in `Config::parse`, and a `missing(...)` entry.
2. Cover it in the `config` tests (valid case and rejected cases).
3. Decide what a reload does with it in `App::reload` (`src/main.rs`): does it
   need a new `Accelerator`, a reconnect, a new virtual device?
4. Update `dist/lowkey-jelly-mouse.conf`, the README table and this page.
