# Acceleration

Implemented in `src/accel.rs`. Ported from libinput (`filter-mouse.c`,
`filter-flat.c`, `filter-custom.c`, `filter.c`). When in doubt, the libinput
source is the reference:
<https://gitlab.freedesktop.org/libinput/libinput/-/tree/main/src>.

## Units

Deltas are normalized to 1000 dpi (`dx * 1000 / dpi`), timestamps are in ms,
velocity is in units/ms (1000 dpi units). All curves take a velocity and return
a unitless **factor** the delta is multiplied by.

## Pipeline (`Accelerator::process`)

1. Normalize the delta by `dpi`.
2. If more than 150 ms passed since the last motion, clear the velocity history.
3. Compute the velocity (see below).
4. Average the factor over the last and the current velocity with Simpson's
   rule: `(f(v) + f(v_last) + 4 f((v + v_last) / 2)) / 6` (as libinput does).
5. Multiply, add the carried remainder, truncate toward zero; keep the
   fraction in `rem_x` / `rem_y` so no sub-unit motion is lost.

## Velocity

`Accelerator::velocity` approximates libinput's trackers: it walks back through
up to 16 recent samples, summing deltas, and stops at

- a sample older than 150 ms,
- a direction change over 90 degrees (libinput uses 8 direction buckets),
- a velocity differing more than 1.0 units/ms from the first estimate.

With no usable history the velocity is `|delta| / 16.67 ms` (libinput's
"first motion" interval).

## Profiles

| Profile | Factor | `speed` |
| --- | --- | --- |
| `flat` | constant `max(0.005, 1 + speed)` | gain |
| `adaptive` | libinput default: `10v+0.3` below 0.07, `1` up to the threshold, then `incline * (v - threshold) + 1`, capped at `max_accel` | shapes the curve: `threshold = max(0.2, 0.4 - 0.25 s)`, `max_accel = 2 + 1.5 s`, `incline = 1.1 + 0.75 s` |
| `custom` | `speed_out(v) / v * gain`, where `speed_out` interpolates the points at `x_i = i * step` linearly and extrapolates the last segment | gain `max(0.005, 1 + speed)` |

**Deviation from libinput:** libinput ignores `speed` for custom profiles. Here
it is a plain multiplier on top of the curve, so users can change the overall
speed without editing the curve (`speed = 0` leaves the curve untouched).

## Adding or changing a profile

1. Add a variant to `config::Profile` and parse/validate it in
   `config::parse_profile`.
2. Implement `Curve` for a new struct in `accel.rs` and construct it in
   `Accelerator::new`.
3. Add unit tests next to the existing ones (known libinput values, edge cases,
   remainder behaviour).
4. Update `docs/config.md`, `dist/lowkey-jelly-mouse.conf` and the README.
