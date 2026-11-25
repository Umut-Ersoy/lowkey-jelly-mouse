//! Parser and validator for the flat `key = value` config format.

use std::collections::HashSet;
use std::path::PathBuf;

/// libinput limits for custom acceleration profiles.
pub const CUSTOM_NPOINTS_MIN: usize = 2;
pub const CUSTOM_NPOINTS_MAX: usize = 256;
pub const CUSTOM_STEP_MIN: f64 = 0.001;
pub const CUSTOM_STEP_MAX: f64 = 1000.0;
pub const CUSTOM_POINT_MAX: f64 = 10000.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Profile {
    Flat,
    Adaptive,
    Custom { step: f64, points: Vec<f64> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub device: PathBuf,
    pub profile: Profile,
    pub speed: f64,
    pub dpi: u32,
    pub virtual_name: String,
}

const KEYS: [&str; 5] = ["device", "accel_profile", "speed", "dpi", "virtual_name"];

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut seen: HashSet<&'static str> = HashSet::new();
        let mut device = None;
        let mut profile = None;
        let mut speed = None;
        let mut dpi = None;
        let mut virtual_name = None;

        for (i, raw) in text.lines().enumerate() {
            let n = i + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("line {n}: expected `key = value`"))?;
            let (key, value) = (key.trim(), value.trim());
            let key: &'static str = KEYS
                .iter()
                .copied()
                .find(|k| *k == key)
                .ok_or_else(|| format!("line {n}: unknown key `{key}`"))?;
            if !seen.insert(key) {
                return Err(format!("line {n}: duplicate key `{key}`"));
            }
            let err = |m: String| format!("line {n}: {key}: {m}");
            match key {
                "device" => {
                    if value.is_empty() {
                        return Err(err("empty path".into()));
                    }
                    let path = PathBuf::from(value);
                    let wild = |s: &str| s.contains(['*', '?']);
                    if path.parent().is_some_and(|p| wild(&p.to_string_lossy())) {
                        return Err(err("wildcards are only allowed in the file name".into()));
                    }
                    device = Some(path);
                }
                "accel_profile" => profile = Some(parse_profile(value).map_err(err)?),
                "speed" => {
                    let v: f64 = value.parse().map_err(|_| err("not a number".into()))?;
                    if !(-1.0..=1.0).contains(&v) {
                        return Err(err("must be within [-1.0, 1.0]".into()));
                    }
                    speed = Some(v);
                }
                "dpi" => {
                    let v: u32 = value.parse().map_err(|_| err("not a positive integer".into()))?;
                    if v == 0 {
                        return Err(err("must be > 0".into()));
                    }
                    dpi = Some(v);
                }
                "virtual_name" => {
                    if value.is_empty() {
                        return Err(err("empty name".into()));
                    }
                    virtual_name = Some(value.to_string());
                }
                _ => unreachable!(),
            }
        }

        let missing = |k: &str| format!("missing required key `{k}`");
        Ok(Config {
            device: device.ok_or_else(|| missing("device"))?,
            profile: profile.ok_or_else(|| missing("accel_profile"))?,
            speed: speed.ok_or_else(|| missing("speed"))?,
            dpi: dpi.ok_or_else(|| missing("dpi"))?,
            virtual_name: virtual_name.ok_or_else(|| missing("virtual_name"))?,
        })
    }
}

fn parse_profile(value: &str) -> Result<Profile, String> {
    let mut it = value.split_whitespace();
    match it.next() {
        Some("flat") if it.next().is_none() => Ok(Profile::Flat),
        Some("adaptive") if it.next().is_none() => Ok(Profile::Adaptive),
        Some("flat") | Some("adaptive") => Err("takes no arguments".into()),
        Some("custom") => {
            let nums: Vec<f64> = it
                .map(|t| t.parse::<f64>().map_err(|_| format!("`{t}` is not a number")))
                .collect::<Result<_, _>>()?;
            let (&step, points) = nums
                .split_first()
                .ok_or("custom needs `<step> <points...>`")?;
            if points.len() < CUSTOM_NPOINTS_MIN || points.len() > CUSTOM_NPOINTS_MAX {
                return Err(format!(
                    "custom needs {CUSTOM_NPOINTS_MIN}..={CUSTOM_NPOINTS_MAX} points, got {}",
                    points.len()
                ));
            }
            if !(CUSTOM_STEP_MIN..=CUSTOM_STEP_MAX).contains(&step) {
                return Err(format!(
                    "step must be within [{CUSTOM_STEP_MIN}, {CUSTOM_STEP_MAX}]"
                ));
            }
            if let Some(p) = points
                .iter()
                .find(|p| !(0.0..=CUSTOM_POINT_MAX).contains(*p))
            {
                return Err(format!("point {p} must be within [0, {CUSTOM_POINT_MAX}]"));
            }
            Ok(Profile::Custom { step, points: points.to_vec() })
        }
        Some(other) => Err(format!("unknown profile `{other}` (flat | adaptive | custom)")),
        None => Err("empty value".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "\
# comment
device = /dev/input/by-id/x-event-mouse
accel_profile = adaptive   # trailing comment
speed = 0.5
dpi = 1600

virtual_name = ljm
";

    #[test]
    fn parses_valid() {
        let c = Config::parse(OK).unwrap();
        assert_eq!(c.profile, Profile::Adaptive);
        assert_eq!(c.speed, 0.5);
        assert_eq!(c.dpi, 1600);
        assert_eq!(c.virtual_name, "ljm");
    }

    #[test]
    fn parses_custom() {
        let t = OK.replace("adaptive", "custom 0.5 0.0 0.6 1.4");
        match Config::parse(&t).unwrap().profile {
            Profile::Custom { step, points } => {
                assert_eq!(step, 0.5);
                assert_eq!(points, vec![0.0, 0.6, 1.4]);
            }
            p => panic!("{p:?}"),
        }
    }

    #[test]
    fn rejects_bad_input() {
        let cases = [
            OK.replace("speed = 0.5\n", ""),
            OK.replace("speed = 0.5", "speed = 2"),
            OK.replace("dpi = 1600", "dpi = 0"),
            OK.replace("adaptive", "custom 0.5 1.0"),
            OK.replace("adaptive", "custom 0 1.0 2.0"),
            OK.replace("adaptive", "custom 0.5 1.0 -2.0"),
            OK.replace("adaptive", "bogus"),
            OK.replace("adaptive", "flat 1"),
            OK.replace("/dev/input/by-id/x", "/dev/input/*/x"),
            format!("{OK}dpi = 800\n"),
            format!("{OK}extra = 1\n"),
            format!("{OK}garbage\n"),
        ];
        for c in cases {
            assert!(Config::parse(&c).is_err(), "should fail:\n{c}");
        }
    }

    #[test]
    fn error_mentions_line() {
        let e = Config::parse(&OK.replace("dpi = 1600", "dpi = x")).unwrap_err();
        assert!(e.starts_with("line 5"), "{e}");
    }
}
