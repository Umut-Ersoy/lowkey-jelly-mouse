# Developer documentation

Entry point for developers and AI agents. Read only the pages relevant to your
task; each page stands on its own.

| Page | Read it when you... |
| --- | --- |
| [architecture.md](architecture.md) | need the big picture: modules, data flow, event loop, device lifecycle |
| [acceleration.md](acceleration.md) | touch `src/accel.rs`: profiles, velocity tracking, differences from libinput |
| [config.md](config.md) | change the config format or add/remove a config key |
| [development.md](development.md) | build, test, lint, run a live test, or follow the code conventions |
| [deployment.md](deployment.md) | touch the Makefile, systemd unit, udev rule, or permissions |
| [decisions.md](decisions.md) | wonder *why* something is the way it is, or hit a known pitfall |

User-facing documentation (install, config reference) lives in the
[project README](../README.md). Keep these pages short and update them in the
same change as the code they describe.
