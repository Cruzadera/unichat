# Publish the backend repository (#105)

Objective: publish the local TuiMessenger fork as the backend's own public repository. Parent: #103.
Branch: `feature/105-0-2-0-publish-the-backend-repository-wit`. Backend fork: local `tuimessenger` clone, branch `publish/dev`.
Delivery: ask-on-risk. Runner: `gofmt -l cmd internal assets`, `make vet`, `make test`, `make build` (backend).

## Specs

- S1: "Create the repository and push the fork (profiles, chat pinning and pinned messages), based on upstream `dev`." "The public repository contains the fork's commits and its licence."
- S2: "Keep the upstream licence and notices." "Keep `LICENSE` and `THIRD_PARTY_NOTICES.md`."
- S3: "Run tests and the build in GitHub Actions (`.github/workflows/`, `make build`, `make test`, `make vet`)." "CI builds and tests pass."
- S4: From `docs/license-decision.md`: "Prominent notices in the backend repository saying that it was modified, with a date, and that it is released under the AGPL-3.0 (section 5a and 5b)."

## Tasks

- T1 (S1-S4, inline): prepare `publish/dev` locally: personal commit identity, modification notice, no upstream publishing jobs. Status: done, committed as `c9b0522`, `0cc2c68` and `d5631a3` in the backend and independently verified without blockers.
- T2 (S1, inline): record the backend repository in UniChat's docs. Status: done.
- T3 (S1, S3, inline): complete the shallow history, create the public repository, push and check CI. Status: done; repository created, `dev` pushed and CI of `454d905` green on Ubuntu and macOS.

## Log

- L1 (2026-12-30): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #105.
- L2 (2026-12-30): the fork at `649609b` is 10 commits over upstream `dev` `95cacbe` (the last fetched ref). Locally gofmt, `make vet`, `make test` (31 packages) and `make build` pass. gitleaks 8.30.1 with the fork's rules finds nothing in those 10 commits.
- L3 (2026-12-30): the clone is shallow, so a new standalone repository needs `git fetch --unshallow origin` before the first push.
- L4 (2026-12-30): the 10 commits carry the work email, because the clone sits outside the personal git config. UniChat's public commits use the personal address, so `publish/dev` rewrites the author on those commits only; `feat/pinned-messages` stays untouched.
- L5 (2026-12-30): the owner chose a standalone repository, `Cruzadera/unichat-backend`, over a GitHub fork named `tuimessenger`.
- L6 (2026-12-30): the backend keeps upstream's branch name: `publish/dev` is pushed as `dev`, its default branch, so CI and Dependabot work unchanged. Release, libsignal and install-script jobs run only in upstream; they would publish releases or test upstream's binaries. actionlint only reports the unknown `macos-15-intel` label, which upstream already uses. RDD is off.
- L7 (2026-12-30): verification: S2 and S4 met; S1 and S3 met locally, with the public repository and remote CI pending (T3). Unverified until then: the macOS test job and gitleaks over the full history. T3 must push only `publish/dev:dev`, never tags, `main` or other branches: those carry unguarded workflows or the work email.
- L8 (2026-12-30): the owner asked "Una pregunta pero no puede estar todo en un mismo repo integrado?" and then "Si lo vamos a unir, yo quiero que una persona externa que utilice fedora o linux descargue la ultima release conecte telegram y whatsapp de manera facil, no tenga que lidiar con el tuimessenger". Explained that this experience is the 0.2.0 goal in either layout. Waiting for the owner to confirm one or two repositories; T2's links and T3 depend on it, and UniChat's changes stay uncommitted.
- L9 (2026-12-30): the owner confirmed two repositories with a single download: "me vale asi entonces, es sobre todo por la descarga". #105 only publishes the backend; bundling it and the QR login belong to other issues of #103. To check there: the recorded plan says a single RPM, while releases also ship an AppImage.
- L10 (2026-12-30): the owner approved "Push, PR y merge". After `git fetch --unshallow`, gitleaks found nothing in the 847 commits scanned and none carries the work email. Upstream `dev` had moved 16 commits (to `ad4fc61`); the published branch keeps the verified base `95cacbe`, so updating from upstream is a follow-up.
- L11 (2026-12-30): `Cruzadera/unichat-backend` is public with `dev` as default branch. The first CI run failed on Ubuntu in `TestPinsWrittenOnlyOnChange`: two refreshes of a chat ran at once, writing twice or leaving an unpinned message pinned (reproduced 9 times in 600 runs). Fixed with a per-chat lock (`3121f4f`, verified without blockers) and a regression test that fails without it (`454d905`), which also starts the 30 s timeout after the lock.
- L12 (2026-12-30): CI run 52788598461 passed (test on Ubuntu and macOS, privacy). The macOS job passed on the third attempt: GitHub assigned no runner the first two times. Follow-ups outside #105: merge upstream `dev`, and review Dependabot's backend pull requests #1 and #2, which fail CI.
