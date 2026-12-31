# Publish version 0.2.0 (#114)

Objective: get 0.2.0 ready and publish it. Parent: #103. Branch: `feature/114-0-2-0-publish-version-0-2-0`, from `057b234`.
Delivery: single-pr. Runner: `scripts/release-check.sh 0.2.0` and `scripts/test-rpm.sh`, format and clippy in a Fedora 45 container.

## Specs

- S1: "Bump versions in `Cargo.toml` and the spec, update `CHANGELOG.md`, follow `docs/releasing.md`."
- S2: "Update the README." (The issue's "`README.md:43` still says nothing has been released." no longer holds.)
- S3: "State that the AppImage still needs a separate backend."
- S4: "Link from the release the exact source of the included backend." "The release links the backend source."
- S5: "Test a new installation and a real migration with a backup."
- S6: "Ask another person to install it without help."
- S7: "The RPM is published and both tests passed."

Assumptions:
- The backend stays pinned at `a0b659af1b83331f2457cd4ea28cbc58ec475ac0`, the one #108 to #113 were checked against.
- No Telegram app keys are built in (`docs/releasing.md`).
- The changelog date is 2026-12-31; it moves to the day of the tag if that is later.

## Tasks

- T1 (S1, S3, inline): version 0.2.0 and changelog. Status: done (`c743ca2`, `f2ee8d2`).
- T2 (S4, inline): the release notes link the backend source. Status: done (`6c6bc4a`).
- T3 (S2, S3, inline): README for someone installing 0.2.0. Status: done (`7deadb5`, `f2ee8d2`).
- T4 (S1, inline): check the candidate and its RPM. Status: done.
- T5 (S5, S6, owner): new installation, real migration and another person's installation. Status: pending, outside this machine.
- T6 (S4, S7, owner authorization): tag `v0.2.0`, push it and check the release. Status: blocked by T5.

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #114.
- L2 (2026-12-31): inline, small shared files, no writer. Risk: item 5 (release and packaging), so an independent verifier runs. RED: `scripts/release-check.sh 0.2.0` on `057b234`.
- L3 (2026-12-31): RED: `scripts/release-check.sh 0.2.0` on a clean clone of `057b234` fails with `Cargo.toml says 0.1.0`. GREEN: it passes on `7deadb5` (format, clippy, tests, Fedora 45 RPM, AppImage). Before the commits: 427 tests, `scripts/test-secret-store.sh` and actionlint pass.
- L4 (2026-12-31): independent verifier (item 5): no blockers, S1-S4 met, S5-S7 wait for the owner. It ran the publish steps for `v0.2.0` with invented packages. Applied its advisories on upgrading from 0.1.0 and on a sentence the README had lost (`f2ee8d2`).
- L5 (2026-12-31): for publishing: "latest release" stays 0.1.0 until the tag, so tag soon after merging. `release-check.sh` refuses a tree with untracked files (`.atl/`), so run it on a clean clone. The license decision asks for a tagged backend commit and `a0b659a` has no tag: the owner's call (also `odd/tasks/rpm-backend.md`, L6). The pull request says `Refs #114`, as merging neither publishes nor tests.
- L6 (2027-01-01): `scripts/test-rpm.sh` passes on Fedora 44 and 45 with 0.2.0 and 0.1.0 both built from this repository on Fedora 44: install, upgrade, removal and upgrade from 0.1.0. Built from `7deadb5`; `f2ee8d2` changes only the README and changelog. The changelog still says 2026-12-31: set the day of the tag before tagging. Not checked: the workflow on GitHub, a real account, another machine.
- L7 (2027-01-01): the commit guard refused `release.yml`; the owner answered "Autorizo el commit (Recommended)" to committing it with `IDH_GUARD_ALLOW_SENSITIVE=1`.
