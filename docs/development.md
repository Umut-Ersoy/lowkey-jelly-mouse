# Development

Requires a recent stable Rust toolchain (edition 2024). Linux only.

## Everyday commands

    make            # cargo build --release --locked
    make test       # cargo test --locked
    cargo clippy --all-targets    # must be warning free
    ./target/release/lowkey-jelly-mouse --check -c dist/lowkey-jelly-mouse.conf

Unit tests cover `config`, `accel` and the glob matching in `device`. They need
no hardware or privileges. `main.rs` (the event loop) has no automated tests;
verify changes there with a live test.

## Live test

Needs read access to the mouse's `/dev/input/event*` and write access to
`/dev/uinput` (root, or the `input` group plus `dist/99-lowkey-jelly-mouse.rules`).
**It grabs the real mouse**: keep a keyboard at hand and stop with `Ctrl+C`.

    ./target/release/lowkey-jelly-mouse -c dist/lowkey-jelly-mouse.conf -v

With `-v` every flush logs `motion (dx, dy) -> (ox, oy)`, so you can check the
curve from the log alone (a ratio above 1 at speed, below 1 when slow, for
`adaptive`). Also check:

- buttons, drag and drop, the wheel
- unplug and replug the mouse (it must be re-grabbed, the virtual device kept)
- edit the config (valid: `config reloaded`; invalid: `reload failed, keeping old config`)

Remember the virtual device must use a flat profile in your own environment,
otherwise you test acceleration twice.

## Conventions

- Keep `config.rs` and `accel.rs` pure (no I/O); put I/O in `device.rs`/`main.rs`.
- Errors in the daemon loop are logged, never fatal, unless the daemon cannot
  continue (startup config errors, poll failures).
- Config errors are plain `String`s with a line number; startup errors use `anyhow`.
- Log levels: `info` lifecycle, `warn` recoverable problems, `error` failures,
  `debug` per-event detail (off by default; it is noisy).
- New behaviour gets a unit test where it is pure. Run `cargo clippy --all-targets`
  and `cargo test` before committing.
- Commit messages: short imperative subject, wrapped body explaining why.
- Update the matching page in `docs/` (and the README, if user visible) in the
  same change.
