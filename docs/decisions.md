# Decisions and pitfalls

## Design decisions

- **evdev grab + uinput instead of a compositor plugin.** Works with any
  compositor/DE/WM. Cost: the virtual device is read by libinput again, so the
  user must give it a flat profile and speed 0 or acceleration is applied twice.
  The README states this prominently.
- **libinput's profiles, not a custom model.** Users already know libinput's
  adaptive/flat/custom semantics; behaviour is ported from its source, with the
  one documented deviation (`speed` on custom, see [acceleration.md](acceleration.md)).
- **Flat `key = value` config, all keys required.** No hidden defaults to
  surprise users; a missing key is a clear error. Hyprland-style blocks were
  considered and rejected.
- **Single thread, `poll` loop.** One device, low rates; no async runtime needed.
  Resource use is about 3 MB RAM and under 0.1 % CPU.
- **Config directory is watched, not the file.** Editors replace files
  atomically (rename), which would drop a watch on the file itself.
- **Reconnect by timer (500 ms), not inotify on `/dev/input`.** Simpler and
  robust against udev timing (the node appears before it is usable).
- **Virtual device outlives the source.** Per-device settings in the user's
  environment (flat profile) must survive unplugging the mouse.
- **No scroll acceleration.** Wheel events pass through unchanged.

## Pitfalls

- **by-id names are not fully stable.** After a reboot the author's mouse
  appeared as `..._E0B134ED5F4B_5-if01-event-mouse`, the daemon could not open
  the old path and, since the virtual device is built from the source's
  capabilities, no virtual device existed either. Hence the wildcard support in
  `device`; keep it.
- **The virtual device only exists after the first successful open.** If a
  user says the device is missing in their DE, check the journal for
  `cannot open ...; retrying` first.
- **Stuck buttons.** A source that vanishes mid-press would leave the button
  down on the virtual device; `release_buttons` emits releases on disconnect
  and when the virtual device is recreated.
- **Timestamps** come from the kernel event (`SYN_REPORT`), not from the wall
  clock at read time, so batching in `fetch_events` does not distort velocity.
- **Truncation, not rounding,** of the accelerated delta, with the remainder
  carried over: symmetric for negative motion and lossless over time. Tests
  therefore allow +-1 unit of slack on sums.
- **Wireless mice sleep.** A sleeping mouse can look like a disconnect or a
  long pause; the 150 ms velocity timeout makes the next motion start cleanly.
