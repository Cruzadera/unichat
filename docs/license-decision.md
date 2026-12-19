# Project license decision

- Status: Accepted
- Date: 2026-12-19
- Issue: #1 (M0 / 01)
- License: MIT

## Context

UniChat is an early-stage Linux desktop messaging client written in Rust. The repository does not yet contain application code or assets. The planned approach separates the Rust desktop UI, messaging logic, and local storage, and connects to a separate backend through a Matrix-compatible adapter.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference only, and [TuiMessenger](https://github.com/whyyor/tuimessenger) is a backend being evaluated. No third-party code or assets are copied into UniChat as part of this decision.

## Options considered

| License | Advantages | Trade-offs |
| --- | --- | --- |
| MIT | Short and permissive; broad compatibility with the Rust ecosystem; simple notice requirement; easy reuse in open and closed projects. | No express patent grant and no copyleft protection for downstream derivatives or network use. |
| Apache-2.0 | Permissive with an express patent grant, patent retaliation terms, and clear attribution and NOTICE requirements; common in the Rust ecosystem. | More formal compliance work for NOTICE files and changed-file notices; still no copyleft. |
| AGPL-3.0 | Strong copyleft that also covers network interaction; keeps distributed and network-served modifications open; includes patent terms. | Broader obligations for distributors and integrators, which can complicate reuse and mixing with other components. |

## Decision

UniChat is licensed under the MIT License, matching the existing `LICENSE` file and README declaration.

Reasons for the choice:

- There is no application code or asset requiring copyleft or patent terms at this stage.
- MIT keeps contribution and distribution obligations minimal while remaining compatible with the Rust crates the project is likely to use.
- The project is a local desktop client with no network service whose source availability needs to be enforced.
- ZapFast is used only as a UI reference and TuiMessenger is evaluated only as a separate backend, so neither requires a different project license today.
- Apache-2.0 would add patent and NOTICE formalities without a current need, and AGPL-3.0 would impose copyleft on downstream reuse without a current requirement.

Revisit this decision if direct reuse of incompatible third-party code or assets becomes necessary, or if the project starts distributing a network service whose users need source-availability guarantees.

## Reuse boundaries

- **TuiMessenger:** Do not copy any TuiMessenger code as part of this decision. Keep the evaluated backend separate behind the Matrix-compatible client adapter, and do not read bridge databases directly. Any future direct reuse of TuiMessenger code or assets requires a documented license review and compatible terms before inclusion.
- **ZapFast:** Use it as a UI reference only. Do not copy source code, icons, images, or other visual assets without verifying their license and adding any required attribution.
- **Third-party dependencies and assets:** Confirm that the license and attribution obligations are compatible with MIT distribution before adding them, and preserve copyright and permission notices. Review copyleft dependencies, such as GPL or AGPL components, before linking or bundling them.
- **Public issues and tests:** Use synthetic examples only. Do not include real chat names, room IDs, conversation content, or credentials.

## References

- [LICENSE](../LICENSE)
- [README](../README.md)
