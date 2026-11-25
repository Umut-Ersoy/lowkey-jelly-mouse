mod accel;
mod config;
mod device;

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::Parser;
use evdev::uinput::VirtualDevice;
use evdev::raw_stream::RawDevice;
use evdev::{EventType, InputEvent, RelativeAxisCode};
use inotify::{Inotify, WatchMask};
use log::{debug, error, info, warn};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

use accel::Accelerator;
use config::Config;

const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;
const RETRY_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Parser)]
#[command(version, about = "Config based pointer acceleration for evdev mice")]
struct Args {
    /// Path of the config file
    #[arg(short, long, default_value = "/etc/lowkey-jelly-mouse.conf")]
    config: PathBuf,
    /// Validate the config file and exit
    #[arg(long)]
    check: bool,
    /// Verbose logging
    #[arg(short, long)]
    verbose: bool,
}

fn load_config(path: &Path) -> Result<Config> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    Config::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

struct App {
    cfg: Config,
    accel: Accelerator,
    src: Option<RawDevice>,
    vdev: Option<VirtualDevice>,
    /// Buttons currently held, so they can be released if the source vanishes.
    pressed: BTreeSet<u16>,
    batch: Vec<InputEvent>,
    dx: i32,
    dy: i32,
    warned_open: bool,
    last_try: Option<Instant>,
}

impl App {
    fn new(cfg: Config) -> Self {
        App {
            accel: Accelerator::new(&cfg),
            cfg,
            src: None,
            vdev: None,
            pressed: BTreeSet::new(),
            batch: Vec::new(),
            dx: 0,
            dy: 0,
            warned_open: false,
            last_try: None,
        }
    }

    fn try_connect(&mut self) {
        self.last_try = Some(Instant::now());
        let opened = device::resolve(&self.cfg.device).and_then(|p| device::open_source(&p));
        let src = match opened {
            Ok(s) => s,
            Err(e) => {
                if !self.warned_open {
                    warn!("cannot open {}: {e}; retrying", self.cfg.device.display());
                    self.warned_open = true;
                } else {
                    debug!("open failed: {e}");
                }
                return;
            }
        };
        if self.vdev.is_none() {
            match device::build_virtual(&src, &self.cfg.virtual_name) {
                Ok(v) => self.vdev = Some(v),
                Err(e) => {
                    error!("cannot create virtual device (is /dev/uinput accessible?): {e}");
                    return; // src dropped -> released
                }
            }
        }
        info!(
            "grabbed {} ({}) -> virtual device `{}`",
            self.cfg.device.display(),
            src.name().unwrap_or("?"),
            self.cfg.virtual_name
        );
        self.warned_open = false;
        self.src = Some(src);
    }

    fn disconnect(&mut self) {
        self.src = None;
        self.batch.clear();
        self.dx = 0;
        self.dy = 0;
        self.release_buttons();
    }

    fn release_buttons(&mut self) {
        if self.pressed.is_empty() {
            return;
        }
        let ev: Vec<InputEvent> = self
            .pressed
            .iter()
            .map(|c| InputEvent::new(EventType::KEY.0, *c, 0))
            .collect();
        self.pressed.clear();
        if let Some(v) = self.vdev.as_mut() {
            let _ = v.emit(&ev);
        }
    }

    fn reload(&mut self, path: &Path) {
        let new = match load_config(path) {
            Ok(c) => c,
            Err(e) => {
                error!("reload failed, keeping old config: {e:#}");
                return;
            }
        };
        if new == self.cfg {
            return;
        }
        let device_changed = new.device != self.cfg.device;
        let vdev_changed = device_changed || new.virtual_name != self.cfg.virtual_name;
        self.accel = Accelerator::new(&new);
        self.cfg = new;
        if device_changed {
            self.disconnect();
        }
        if vdev_changed {
            self.release_buttons();
            self.vdev = None;
            self.disconnect();
        }
        self.warned_open = false;
        info!("config reloaded");
    }

    fn read_source(&mut self) {
        let Some(src) = self.src.as_mut() else { return };
        let res = src.fetch_events().map(|it| it.collect::<Vec<InputEvent>>());
        let events = match res {
            Ok(ev) => ev,
            Err(e) if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::Interrupted => {
                return;
            }
            Err(e) => {
                warn!("lost {}: {e}", self.cfg.device.display());
                self.disconnect();
                return;
            }
        };
        for ev in events {
            self.handle_event(ev);
        }
    }

    fn handle_event(&mut self, ev: InputEvent) {
        match ev.event_type() {
            EventType::SYNCHRONIZATION => match ev.code() {
                SYN_REPORT => self.flush(ev),
                SYN_DROPPED => {
                    self.batch.clear();
                    self.dx = 0;
                    self.dy = 0;
                }
                _ => {}
            },
            EventType::RELATIVE if ev.code() == RelativeAxisCode::REL_X.0 => self.dx += ev.value(),
            EventType::RELATIVE if ev.code() == RelativeAxisCode::REL_Y.0 => self.dy += ev.value(),
            EventType::KEY => {
                if ev.value() == 0 {
                    self.pressed.remove(&ev.code());
                } else {
                    self.pressed.insert(ev.code());
                }
                self.batch.push(ev);
            }
            EventType::RELATIVE => self.batch.push(ev),
            _ => {} // MSC etc. are not mirrored
        }
    }

    fn flush(&mut self, syn: InputEvent) {
        let t_ms = syn
            .timestamp()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        let (ox, oy) = self.accel.process(self.dx, self.dy, t_ms);
        debug!("motion ({}, {}) -> ({ox}, {oy})", self.dx, self.dy);
        self.dx = 0;
        self.dy = 0;
        let mut out = std::mem::take(&mut self.batch);
        if ox != 0 {
            out.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, ox));
        }
        if oy != 0 {
            out.push(InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, oy));
        }
        if out.is_empty() {
            return;
        }
        if let Some(Err(e)) = self.vdev.as_mut().map(|v| v.emit(&out)) {
            error!("virtual device write failed: {e}");
        }
        out.clear();
        self.batch = out;
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    env_logger::Builder::new()
        .filter_level(if args.verbose { log::LevelFilter::Debug } else { log::LevelFilter::Info })
        .format_timestamp(None)
        .init();

    let cfg = load_config(&args.config)?;
    if args.check {
        println!("{}: OK", args.config.display());
        return Ok(());
    }

    let quit = Arc::new(AtomicBool::new(false));
    let hup = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(sig, quit.clone())?;
    }
    signal_hook::flag::register(signal_hook::consts::SIGHUP, hup.clone())?;

    // Watch the config's directory: editors usually replace the file atomically.
    let cfg_abs = std::fs::canonicalize(&args.config)?;
    let cfg_dir = cfg_abs.parent().context("config has no parent directory")?;
    let cfg_name = cfg_abs.file_name().context("config has no file name")?.to_owned();
    let mut ino = Inotify::init()?;
    ino.watches()
        .add(cfg_dir, WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE)
        .context("cannot watch config directory")?;

    let mut app = App::new(cfg);
    info!("started with {}", args.config.display());
    let mut buf = [0u8; 4096];

    while !quit.load(Ordering::Relaxed) {
        if hup.swap(false, Ordering::Relaxed) {
            app.reload(&args.config);
        }
        if app.src.is_none() {
            let due = app.last_try.is_none_or(|t| t.elapsed() >= RETRY_INTERVAL);
            if due {
                app.try_connect();
            }
        }

        let (ino_ready, src_ready) = {
            let mut fds = vec![PollFd::new(ino.as_fd(), PollFlags::POLLIN)];
            if let Some(s) = app.src.as_ref() {
                fds.push(PollFd::new(s.as_fd(), PollFlags::POLLIN));
            }
            let timeout = if app.src.is_some() { 1000u16 } else { 250 };
            match poll(&mut fds, PollTimeout::from(timeout)) {
                Ok(_) => {}
                Err(nix::errno::Errno::EINTR) => continue,
                Err(e) => bail!("poll failed: {e}"),
            }
            let ready = |f: &PollFd| f.revents().is_some_and(|r| !r.is_empty());
            (ready(&fds[0]), fds.get(1).is_some_and(ready))
        };

        if ino_ready {
            let mut changed = false;
            match ino.read_events(&mut buf) {
                Ok(events) => {
                    for e in events {
                        changed |= e.name.is_some_and(|n| n == cfg_name.as_os_str());
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => warn!("inotify: {e}"),
            }
            if changed {
                app.reload(&args.config);
            }
        }
        if src_ready {
            app.read_source();
        }
    }

    info!("shutting down");
    app.disconnect();
    Ok(())
}
