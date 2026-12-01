# lowkey-jelly-mouse

Config based pointer acceleration for evdev mice, written in Rust. It runs in
userspace and works with any compositor, DE or WM. It implements libinput's
acceleration profiles (flat, adaptive and the
[custom profile](https://wayland.freedesktop.org/libinput/doc/latest/pointer-acceleration.html#the-custom-acceleration-profile)).

## How it works

The daemon grabs the mouse you select (`EVIOCGRAB`), applies the acceleration
curve to its motion, and re-emits everything through a `uinput` virtual mouse.
Buttons and wheel events are passed through unchanged.

**Important:** the virtual mouse is read by libinput again. Configure your
environment so that this virtual device (`virtual_name`) uses the **flat**
profile with speed 0, otherwise acceleration is applied twice.

## Build and install

    make
    sudo make install

`make` builds as your normal user; `sudo make install` installs the binary
(`/usr/local/bin`), the systemd unit, and the config (`/etc/lowkey-jelly-mouse.conf`,
**never overwritten** if it exists), then enables and (re)starts the service. Edit the
config's `device` line first (see `ls /dev/input/by-id/`); it is reloaded automatically.

Other targets: `make uninstall` (keeps the config), `make install-udev` (only needed to
run the daemon as a non-root user), `make test`. Variables: `PREFIX`, `BINDIR`,
`SYSCONFDIR`, `UNITDIR`; set `DESTDIR` to stage the files without touching the system.

## Config

Flat `key = value` file, `#` starts a comment. All keys are required.

| key | value |
| --- | --- |
| `device` | path of the mouse, preferably under `/dev/input/by-id/`. The file name may contain `*` and `?` wildcards (udev sometimes adds a suffix such as `_5` to by-id names); with several matches the first one is used and a warning is logged |
| `accel_profile` | `flat`, `adaptive`, or `custom <step> <points...>` |
| `speed` | `-1.0` to `1.0`. `adaptive`: libinput's speed setting. `flat` and `custom`: output is multiplied by `1 + speed`, so a custom curve can be sped up or down without editing it |
| `dpi` | mouse resolution; motion is normalized to 1000 dpi |
| `virtual_name` | name of the virtual device |

`custom`: `points` (2 to 256 values, 0 to 10000) is the output speed for input
speeds `0, step, 2*step, ...` in units/ms at 1000 dpi; `step` is 0.001 to 1000.

## Usage

    lowkey-jelly-mouse [-c FILE] [--check] [-v]

- `--check` validates the config and exits.
- The config is reloaded when the file changes or on `SIGHUP`. An invalid
  config is logged and the previous one stays active.
- If the mouse disconnects, the virtual device stays alive and the daemon
  re-grabs the mouse when it comes back.

## Development

Architecture, conventions and testing notes for contributors (and AI agents)
are in [docs/](docs/README.md).
