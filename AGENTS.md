# AGENTS.md

Instructions for AI coding agents working on `lowkey-jelly-mouse`: a Rust
userspace daemon that applies libinput-style pointer acceleration to an evdev
mouse (grab + uinput virtual device), configured by a flat `.conf` file.

**Start with [docs/README.md](docs/README.md)** and read only the pages that
match your task:

- architecture, event loop, device lifecycle: `docs/architecture.md`
- acceleration math, libinput differences: `docs/acceleration.md`
- config format and adding keys: `docs/config.md`
- build, test, live test, conventions: `docs/development.md`
- Makefile, systemd, udev: `docs/deployment.md`
- why things are the way they are, known pitfalls: `docs/decisions.md`

## Rules

- Before finishing: `cargo test` and `cargo clippy --all-targets` must pass
  with no warnings.
- Keep `src/config.rs` and `src/accel.rs` free of I/O.
- Update the matching `docs/` page and, for user visible changes, the README
  and `dist/lowkey-jelly-mouse.conf`, in the same change.
- The daemon grabs the user's real mouse. **Never run it against a real device
  unless the user asked for a live test**, and always bound it (for example
  `timeout 10 ...`) so the grab is released.
- Do not `sudo`, install, enable services or edit `/etc` yourself; give the user
  the command instead. Use `make install DESTDIR=<empty dir>` to test the
  Makefile.
- Do not commit or push unless asked.
