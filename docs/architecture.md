# Architecture

`lowkey-jelly-mouse` is a single-threaded userspace daemon. It grabs one evdev
mouse, applies a libinput-style acceleration profile to its motion and
re-emits every event through a `uinput` virtual mouse.

```
physical mouse --EVIOCGRAB--> daemon --uinput--> virtual mouse --> libinput / compositor
 (/dev/input/by-id/...)        accel                (virtual_name)   (must use a flat profile)
```

## Modules

| File | Responsibility |
| --- | --- |
| `src/main.rs` | CLI (`clap`), signal and inotify setup, `App` state, the poll loop, event batching |
| `src/config.rs` | `Config`/`Profile` types, parser, validation (pure, no I/O) |
| `src/accel.rs` | `Accelerator`: velocity tracking, profile curves, sub-unit remainder |
| `src/device.rs` | device path glob resolution, grabbing the source, building the virtual device |

Dependencies point one way: `main` uses the other three, `accel` uses `config`
types, `config` and `device` use nothing from the crate. Keep it that way:
`config.rs` and `accel.rs` stay free of I/O so they can be unit tested.

## Event flow

`App::read_source` reads events from the grabbed device and passes them to
`App::handle_event`, which batches them until `SYN_REPORT`:

- `REL_X` / `REL_Y` are summed into `dx` / `dy` (not forwarded as is).
- `KEY` events are kept in the batch and tracked in `pressed`.
- Other `REL` axes (wheel, hi-res wheel) are kept in the batch unchanged.
- Everything else (e.g. `MSC`) is dropped; the virtual device does not
  advertise it.
- `SYN_DROPPED` discards the current batch.

On `SYN_REPORT`, `App::flush` runs `Accelerator::process(dx, dy, timestamp_ms)`,
appends the accelerated `REL_X`/`REL_Y` (if non-zero) to the batch and emits it.
`VirtualDevice::emit` appends the `SYN_REPORT` itself.

## Main loop

`poll` over two fds: the inotify fd (config directory) and, when connected, the
source device. The timeout is 1000 ms when connected and 250 ms when not, so
`SIGINT`/`SIGTERM`/`SIGHUP` flags (set by `signal-hook`) are noticed promptly.

## Device lifecycle

- **Disconnected** (`src` is `None`): every 500 ms (`RETRY_INTERVAL`)
  `try_connect` resolves the path (`device::resolve`), opens and grabs it.
  The first failure logs a warning; later ones only log at debug level.
- **Connected:** the virtual device is created *from the source's
  capabilities* on the first successful open, so it does not exist before the
  mouse has been seen once.
- **Lost** (read error such as `ENODEV`): `disconnect` drops the source, clears
  the batch and emits releases for held buttons. The virtual device stays alive
  so per-device settings in the user's environment survive reconnects.
- **Reload** (`App::reload`): re-parse the config; on error keep the old one.
  The `Accelerator` is rebuilt on any change. A changed `device` drops the
  source; a changed `device` or `virtual_name` also destroys the virtual device
  (it is recreated on the next connect).
- **Shutdown:** `SIGINT`/`SIGTERM` leave the loop; dropping the device releases
  the grab.
