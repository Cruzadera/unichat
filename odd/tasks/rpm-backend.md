# Ship the backend in the Fedora RPM (#108)

Objective: the Fedora RPM installs UniChat and its backend. Parent: #103. Branch: `feature/108-0-2-0-ship-the-backend-in-the-fedora-rpm`.
Delivery: ask-on-risk. Runner: `scripts/build-rpm.sh`, `scripts/test-rpm.sh`, `cargo test`, actionlint.

## Specs

- S1: "UniChat pins the exact backend version that is packaged." "The RPM contains the pinned backend, its unit and licences."
- S2: "Second source in `packaging/unichat.spec` with Go, SQLite/cgo and the `goolm,sqlite_fts5` build tags; update `scripts/build-rpm.sh`."
- S3: "The RPM adds the executable, its systemd user service and the licences."
- S4: "Update `License:` and `%description`, which says the backend is not part of the package."
- S5: "Extend `.github/workflows/release.yml` to test install, upgrade and uninstall (only install is covered today)." "CI installs, upgrades and uninstalls the package successfully."
- S6 (from `docs/license-decision.md`, not in the issue): the release offers the Corresponding Source of the exact backend binary (tagged commit, Go modules built into it, build scripts) next to the package.

Assumptions: pin is backend `dev` commit `a0b659af1b83331f2457cd4ea28cbc58ec475ac0`; the service is installed but not enabled (UniChat managing it belongs to a sibling issue of #103); no Telegram key is added to CI (terms conflicts of decision 0104 are open), the build only passes `TELEGRAM_API_ID`/`TELEGRAM_API_HASH` through; the user runs Fedora 45, releases are built on Fedora 44.

## Tasks

- T1 (S1-S4, inline): spec, unit, Go licence notices and build script. Status: done (`c92f0b6`).
- T2 (S5, inline): install, upgrade and uninstall test, run by the release workflow. Status: done (`c92f0b6`).
- T3 (S6, inline): publish the backend source with the release. Status: done (`c92f0b6`).
- T4 (S1-S6, inline): README, releasing notes and changelog. Status: done (`c92f0b6`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #108.
- L2 (2026-12-31): the user added "Estoy en Fedora 45 para que lo tengas en cuenta".
- L3 (2026-12-31): Fedora 44 ships Go 1.26.12 and the backend needs 1.27, so the build lets Go fetch the toolchain its `go.mod` names (`GOTOOLCHAIN=auto`). Nothing in the backend uses FTS5 since #106; the tag is kept because S2 asks for it. Route: inline, one unit, no writer reason. Risk: item 5, so an independent verifier runs.
- L4 (2026-12-31): RED: `scripts/test-rpm.sh` on the 0.1.0 package built from its tag fails with `missing /usr/bin/unichat-backend`. `scripts/build-rpm.sh` in a Fedora 44 container then built the new package (from a scratch snapshot, as it builds committed files). The Rust licence notices are byte-identical to the previous script's. actionlint passes. `systemd-analyze --user` needs `XDG_RUNTIME_DIR` in a container.
- L5 (2026-12-31): GREEN: `scripts/test-rpm.sh` passes on Fedora 44 and 45, including the upgrade from 0.1.0, and `scripts/build-rpm.sh` also builds natively on Fedora 45. In a Fedora 45 container running systemd, the user unit installed disabled, started when enabled (password file 0600), restarted on upgrade, stopped on removal and kept its data.
- L6 (2026-12-31): independent verifier (release/packaging, item 5): no blockers; S1-S5 met locally, S6 offers the source but the pinned backend commit has no tag, which the license decision asks for ("tagged commit"); tagging it is the owner's call before a release. The published tarball rebuilds offline with identical notices. Applied its advisories: the test now requires the unit to be installed and disabled, `%description` names the source URL, two doc claims fixed.
- L7 (2026-12-31): not checked: the workflow on GitHub (it also needs the v0.1.0 release to have an RPM asset) and a real Telegram or WhatsApp login.
