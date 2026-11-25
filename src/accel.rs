//! Pointer acceleration: ports of libinput's flat, adaptive and custom profiles.
//!
//! Units: deltas are normalized to 1000 dpi, velocities are in units/ms.

use std::collections::VecDeque;

use crate::config::{Config, Profile};

/// Velocity window, same as libinput's tracker timeout.
const MOTION_TIMEOUT_MS: f64 = 150.0;
/// Velocity samples that differ more than this from the first are ignored.
const MAX_VELOCITY_DIFF: f64 = 1.0;
/// Assumed interval for the first motion after a pause (libinput: 1/60 s).
const FIRST_MOTION_INTERVAL_MS: f64 = 1000.0 / 60.0;
const MAX_SAMPLES: usize = 16;

/// Maps a velocity to an acceleration factor.
trait Curve {
    fn factor(&self, velocity: f64) -> f64;
}

struct FlatCurve(f64);

impl Curve for FlatCurve {
    fn factor(&self, _: f64) -> f64 {
        self.0
    }
}

/// libinput `pointer_accel_profile_linear` + `accelerator_set_speed`.
struct AdaptiveCurve {
    threshold: f64,
    max_accel: f64,
    incline: f64,
}

impl AdaptiveCurve {
    fn new(speed: f64) -> Self {
        AdaptiveCurve {
            threshold: (0.4 - 0.25 * speed).max(0.2),
            max_accel: 2.0 + speed * 1.5,
            incline: 1.1 + speed * 0.75,
        }
    }
}

impl Curve for AdaptiveCurve {
    fn factor(&self, v: f64) -> f64 {
        let f = if v < 0.07 {
            10.0 * v + 0.3
        } else if v < self.threshold {
            1.0
        } else {
            self.incline * (v - self.threshold) + 1.0
        };
        f.min(self.max_accel)
    }
}

/// libinput custom profile: piecewise linear speed-in -> speed-out map.
struct CustomCurve {
    step: f64,
    points: Vec<f64>,
    /// Overall speed multiplier from the `speed` setting (1 + speed).
    /// libinput ignores speed for custom profiles; this is an extension.
    gain: f64,
}

impl CustomCurve {
    fn speed_out(&self, v: f64) -> f64 {
        let n = self.points.len();
        let idx = (v / self.step).min((n - 2) as f64);
        let i = idx as usize;
        let (x0, x1) = (self.step * i as f64, self.step * (i + 1) as f64);
        let (y0, y1) = (self.points[i], self.points[i + 1]);
        (y0 * (x1 - v) + y1 * (v - x0)) / self.step
    }
}

impl Curve for CustomCurve {
    fn factor(&self, v: f64) -> f64 {
        self.speed_out(v) / v.max(1e-9) * self.gain
    }
}

struct Sample {
    t: f64,
    x: f64,
    y: f64,
}

pub struct Accelerator {
    curve: Box<dyn Curve>,
    dpi_scale: f64,
    samples: VecDeque<Sample>,
    last_velocity: f64,
    last_time: f64,
    rem_x: f64,
    rem_y: f64,
}

impl Accelerator {
    pub fn new(cfg: &Config) -> Self {
        let curve: Box<dyn Curve> = match &cfg.profile {
            Profile::Flat => Box::new(FlatCurve((1.0 + cfg.speed).max(0.005))),
            Profile::Adaptive => Box::new(AdaptiveCurve::new(cfg.speed)),
            Profile::Custom { step, points } => Box::new(CustomCurve {
                step: *step,
                points: points.clone(),
                gain: (1.0 + cfg.speed).max(0.005),
            }),
        };
        Accelerator {
            curve,
            dpi_scale: 1000.0 / cfg.dpi as f64,
            samples: VecDeque::new(),
            last_velocity: 0.0,
            last_time: f64::NEG_INFINITY,
            rem_x: 0.0,
            rem_y: 0.0,
        }
    }

    /// Accelerate a raw motion delta that happened at `t_ms`.
    /// Returns the integer delta to emit; sub-unit remainders carry over.
    pub fn process(&mut self, dx: i32, dy: i32, t_ms: f64) -> (i32, i32) {
        if dx == 0 && dy == 0 {
            return (0, 0);
        }
        let (nx, ny) = (dx as f64 * self.dpi_scale, dy as f64 * self.dpi_scale);

        if t_ms - self.last_time > MOTION_TIMEOUT_MS {
            self.samples.clear();
            self.last_velocity = 0.0;
        }
        self.last_time = t_ms;

        let velocity = self.velocity(nx, ny, t_ms);
        let f = (self.curve.factor(velocity)
            + self.curve.factor(self.last_velocity)
            + 4.0 * self.curve.factor((velocity + self.last_velocity) / 2.0))
            / 6.0;
        self.last_velocity = velocity;

        let ox = nx * f + self.rem_x;
        let oy = ny * f + self.rem_y;
        let (ix, iy) = (ox.trunc(), oy.trunc());
        self.rem_x = ox - ix;
        self.rem_y = oy - iy;
        (ix as i32, iy as i32)
    }

    /// Feed the new delta and compute the current velocity the way libinput's
    /// trackers do: average over recent same-direction samples.
    fn velocity(&mut self, nx: f64, ny: f64, t: f64) -> f64 {
        let mut cum = (nx, ny);
        let mut result = 0.0;
        let mut initial = 0.0;
        for s in self.samples.iter().rev() {
            let dt = t - s.t;
            if dt > MOTION_TIMEOUT_MS {
                break;
            }
            // Stop at a direction change of more than 90 degrees.
            if s.x * nx + s.y * ny < 0.0 {
                break;
            }
            let v = cum.0.hypot(cum.1) / (dt + 0.001);
            if initial == 0.0 {
                initial = v;
                result = v;
            } else if (initial - v).abs() > MAX_VELOCITY_DIFF {
                break;
            } else {
                result = v;
            }
            cum.0 += s.x;
            cum.1 += s.y;
        }
        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { t, x: nx, y: ny });

        if result == 0.0 {
            nx.hypot(ny) / FIRST_MOTION_INTERVAL_MS
        } else {
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(profile: Profile, speed: f64, dpi: u32) -> Config {
        Config {
            device: "/x".into(),
            profile,
            speed,
            dpi,
            virtual_name: "t".into(),
        }
    }

    #[test]
    fn flat_scales_and_keeps_remainder() {
        let mut a = Accelerator::new(&cfg(Profile::Flat, 0.5, 1000));
        // factor 1.5: 1 -> 1 (rem .5), 1 -> 2 (1.5+.5=2.0 -> 2? ) check totals
        let total: i32 = (0..10).map(|i| a.process(1, 0, i as f64 * 8.0).0).sum();
        assert_eq!(total, 15);
    }

    #[test]
    fn flat_negative_and_dpi() {
        let mut a = Accelerator::new(&cfg(Profile::Flat, 0.0, 2000));
        let total: i32 = (0..10).map(|i| a.process(-2, 0, i as f64 * 8.0).0).sum();
        assert_eq!(total, -10);
    }

    #[test]
    fn adaptive_shape() {
        let c = AdaptiveCurve::new(0.0);
        assert!((c.factor(0.0) - 0.3).abs() < 1e-12);
        assert!((c.factor(0.07) - 1.0).abs() < 1e-12);
        assert_eq!(c.factor(0.3), 1.0);
        assert!((c.factor(0.4) - 1.0).abs() < 1e-12);
        assert!((c.factor(1.0) - (1.1 * 0.6 + 1.0)).abs() < 1e-12);
        assert_eq!(c.factor(100.0), 2.0);
        let fast = AdaptiveCurve::new(1.0);
        assert_eq!(fast.max_accel, 3.5);
        assert!((fast.threshold - 0.2).abs() < 1e-12);
    }

    #[test]
    fn custom_interpolates_and_extrapolates() {
        let c = CustomCurve { step: 0.5, points: vec![0.0, 0.6, 1.4], gain: 1.0 };
        assert!((c.speed_out(0.25) - 0.3).abs() < 1e-12);
        assert!((c.speed_out(0.5) - 0.6).abs() < 1e-12);
        assert!((c.speed_out(0.75) - 1.0).abs() < 1e-12);
        // beyond the last point: slope of the last segment continues
        assert!((c.speed_out(1.5) - 2.2).abs() < 1e-12);
        assert!((c.factor(0.5) - 1.2).abs() < 1e-12);
    }

    #[test]
    fn custom_constant_factor() {
        // libinput docs: points [0, 2] w/ step 1 -> factor 2 everywhere
        let c = CustomCurve { step: 1.0, points: vec![0.0, 2.0], gain: 1.0 };
        for v in [0.1, 1.0, 7.0] {
            assert!((c.factor(v) - 2.0).abs() < 1e-12);
        }
    }

    #[test]
    fn custom_speed_scales_output() {
        let profile = Profile::Custom { step: 1.0, points: vec![0.0, 2.0] };
        let total = |speed: f64| -> i32 {
            let mut a = Accelerator::new(&cfg(profile.clone(), speed, 1000));
            (0..20).map(|i| a.process(2, 0, i as f64 * 8.0).0).sum()
        };
        // factor 2 on 2 units * 20 events = 80 units; remainders may leave
        // up to one unit unsent at the end.
        for (speed, want) in [(0.0, 80), (0.5, 120), (-0.5, 40)] {
            let got = total(speed);
            assert!((want - 1..=want).contains(&got), "speed {speed}: {got} vs {want}");
        }
    }

    #[test]
    fn timeout_resets_history() {
        let mut a = Accelerator::new(&cfg(Profile::Adaptive, 0.0, 1000));
        a.process(5, 0, 0.0);
        a.process(5, 0, 8.0);
        a.process(1, 0, 1000.0);
        assert_eq!(a.samples.len(), 1);
    }
}
