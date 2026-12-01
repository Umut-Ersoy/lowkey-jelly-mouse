# Deployment

## Makefile

`make` builds as the normal user, `sudo make install` installs. `install` does
not build (so `sudo` never runs cargo or leaves root-owned files in `target/`).

| Target | Effect |
| --- | --- |
| `install` | binary to `$(BINDIR)`, unit to `$(UNITDIR)` (paths in the unit are rewritten with `sed` to match `BINDIR`/`SYSCONFDIR`), default config to `$(SYSCONFDIR)` **only if absent**; then `daemon-reload`, `enable`, `restart` |
| `uninstall` | `disable --now`, removes binary, unit and udev rule; keeps the config |
| `install-udev` | installs `dist/99-lowkey-jelly-mouse.rules` and reloads udev |
| `test` | `cargo test --locked` |

Defaults: `PREFIX=/usr/local`, `SYSCONFDIR=/etc`, `UNITDIR=/etc/systemd/system`.
Setting `DESTDIR` stages files without touching the system and skips every
`systemctl`/`udevadm` call; use it to test Makefile changes:

    make install DESTDIR=/some/empty/dir

## Service

`dist/lowkey-jelly-mouse.service` runs the daemon as root with
`Restart=on-failure`, after `systemd-udev-settle`. `ExecReload` sends `SIGHUP`
(the config is also reloaded automatically when the file changes). Logs go to
the journal: `journalctl -fu lowkey-jelly-mouse`.

The daemon survives starting before the mouse exists (it retries), so ordering
against the device is not required.

## Permissions

Needs `/dev/uinput` (create virtual device) and the mouse's evdev node. Root
has both. To run as a normal user, add the user to the `input` group and
install the udev rule (`make install-udev`); this is untested in the unit.

## Stopping a misbehaving daemon

The grab is released when the process exits, so
`sudo systemctl stop lowkey-jelly-mouse` always gives the mouse back.
