PREFIX     ?= /usr/local
BINDIR     ?= $(PREFIX)/bin
SYSCONFDIR ?= /etc
UNITDIR    ?= /etc/systemd/system
UDEVDIR    ?= /etc/udev/rules.d
NAME        = lowkey-jelly-mouse

.PHONY: all build install uninstall install-udev test

all build:
	cargo build --release --locked

test:
	cargo test --locked

# Build first as your normal user (`make`), then `sudo make install`.
# Set DESTDIR to stage the files without touching the system (no systemctl calls).
install:
	@test -x target/release/$(NAME) || { echo "binary missing: run 'make' first (as your normal user)"; exit 1; }
	install -Dm755 target/release/$(NAME) $(DESTDIR)$(BINDIR)/$(NAME)
	sed 's|/usr/local/bin/|$(BINDIR)/|; s|/etc/$(NAME).conf|$(SYSCONFDIR)/$(NAME).conf|' dist/$(NAME).service > dist/.$(NAME).service.tmp
	install -Dm644 dist/.$(NAME).service.tmp $(DESTDIR)$(UNITDIR)/$(NAME).service
	@rm -f dist/.$(NAME).service.tmp
	@if [ -e $(DESTDIR)$(SYSCONFDIR)/$(NAME).conf ]; then \
		echo "keeping existing $(SYSCONFDIR)/$(NAME).conf"; \
	else \
		install -Dm644 dist/$(NAME).conf $(DESTDIR)$(SYSCONFDIR)/$(NAME).conf; \
		echo "installed $(SYSCONFDIR)/$(NAME).conf: edit the device line!"; \
	fi
ifeq ($(DESTDIR),)
	systemctl daemon-reload
	systemctl enable $(NAME).service
	systemctl restart $(NAME).service
	@echo "service enabled and (re)started: journalctl -fu $(NAME)"
endif

# Only needed to run the daemon as a non-root user.
install-udev:
	install -Dm644 dist/99-$(NAME).rules $(DESTDIR)$(UDEVDIR)/99-$(NAME).rules
ifeq ($(DESTDIR),)
	udevadm control --reload
	udevadm trigger --subsystem-match=misc --sysname-match=uinput
endif

# The config file is kept.
uninstall:
ifeq ($(DESTDIR),)
	-systemctl disable --now $(NAME).service
endif
	rm -f $(DESTDIR)$(BINDIR)/$(NAME) $(DESTDIR)$(UNITDIR)/$(NAME).service $(DESTDIR)$(UDEVDIR)/99-$(NAME).rules
ifeq ($(DESTDIR),)
	systemctl daemon-reload
endif
	@echo "kept $(SYSCONFDIR)/$(NAME).conf"
