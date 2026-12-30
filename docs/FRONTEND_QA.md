# Rust frontend validation

Date: 2026-12-29. Scope: the source and a disposable local native instance. Implementation and browser checks were performed in separate passes by one agent. This is not an independent audit.

## Build and automated checks

- Leptos frontend compiled to browser WebAssembly.
- Rust formatting and Clippy with warnings denied passed for UI, native, core, and edge targets.
- 55 core tests and 15 native tests passed: 70 Rust tests.
- 8 Node WebCrypto, photo, and disposable-server integration tests passed.
- 11 Python source/privacy/package tests passed.
- JavaScript syntax checks passed for the loader and capability bridge.
- The Rust/Wasm Cloudflare package built successfully with worker-build 0.10.0.
- A clean extraction of the source ZIP built its frontend and native server without pre-generated assets.
- A fresh cargo-audit scan of 283 dependencies reported zero known vulnerabilities and two informational unmaintained warnings: chrono 0.4.46 (RUSTSEC-2026-0543) and paste 1.0.15 (RUSTSEC-2024-0436). Those warnings are not resolved or suppressed.
- The tracked-source privacy scan reported no findings. Generated frontend/worker output is excluded from source publication.

The existing key, E2EE, and photo modules are unchanged. Backend authorization/storage adapters are unchanged. Core changes serve the new assets and allow same-origin WebAssembly compilation under CSP.

## Real browser acceptance

Command: `python3 scripts/test_ui_browser.py --browser /path/to/chromium --output outputs/ui-qa`

A real Chromium headless runner was used at desktop 1440 x 1000 and guest mobile 390 x 844 sizes. Test data, credentials, cookies, and browser keys were created only for a temporary native server.

| Criterion | Result |
| --- | --- |
| Rust/Wasm mounts; two host sessions enter; fragments are removed; export UI is absent | PASS |
| Legacy history remains visible and labeled | PASS |
| Two host browsers generate keys, pair, enable E2EE, and decrypt new content | PASS |
| Guest redeems a single-use invite, sees minimal UI, and exchanges E2EE text | PASS |
| Browser normalizes a photo, encrypts it, and recipients display the decrypted image | PASS |
| Desktop and mobile fit without horizontal overflow | PASS |
| IME composition does not send a partial message | PASS |
| Message markup is inert text | PASS |
| Guest deletion produces a host-only request | PASS |
| A new four-person encrypted room has separate history and guest access | PASS |
| Reset through the UI preserves host sessions, encryption, and another room | PASS |
| Reload retains the pinned session, selected room, and E2EE keys | PASS |
| Revocation returns the guest to the gate and removes rendered content | PASS |
| A third host browser is rejected | PASS |
| No uncaught browser runtime errors | PASS |

## Limits

No existing live conversation was reset, migrated, or used for destructive testing. Browser viewport testing is not a real-device performance test. Safari/Firefox, ARM64/container execution, and independent protocol review remain separate work.

The build emits an inherited wasm-bindgen warning about stripped target-feature metadata. Native tests, browser execution, and worker compilation passed despite that warning. A successful local worker build is not by itself evidence of deployment to a particular cloud instance. The first reported cloud build failed, but a later provider build log confirms successful frontend compilation and deployment. A failed check alone must not be treated as the latest deployment state.

## Follow-up: instance pause and photo UI

The follow-up passed 58 core plus 15 native tests (73 Rust total), the 8 Node tests, 11 Python release tests, and 17 real-browser criteria. Three new Rust tests cover pause authority, root/child/guest/media blocking, and state preservation. The browser check also restarts the native server while paused, verifies guest API denial persists, and resumes through the pinned host without losing E2EE keys. Photo context-menu and drag-start events are canceled; this does not prevent screenshots or extraction. See AVAILABILITY.md. No production instance was paused as a test. The earlier provider-log issue is resolved: a later build successfully deployed the Rust frontend. Pause/photo changes require their own subsequent deployment.

## Room navigation follow-up

The host has a back-to-rooms picker in the conversation header. Background polling
no longer toggles the room buttons' disabled state. An unchanged room list keeps
its existing DOM nodes. A selection during an in-flight request is applied after
that request completes.

Validation on disposable native data: scripts/check.sh passed (58 core + 15 native
Rust tests, 8 Node tests, formatting and Clippy). The Chromium run passed all
18 acceptance criteria. The added criterion uses a 390 x 844 host viewport, holds
a real state response, checks the room button remains enabled and the same DOM
node, then selects another room through the back picker while loading. It verifies
that the picker closes and the selected room's own history appears. Guest views
still have no room navigation. These results do not establish production deployment.

## Background control state follow-up (0.5.0-rc.2)

The previous room-navigation criterion did not cover the host conversation action
buttons. Background transport now has a separate flag from foreground loading.
Actions selected during a refresh are serialized after it; loss of authorization
clears queued work. Room navigation and writes keep their explicit loading/busy guards.

The expanded browser test watches every visible host and guest button across three
real polls, with delayed responses. It samples DOM identity, disabled state and
computed opacity every 25 ms, including both host conversation action buttons.
It also sends during a held poll, checks exactly one encrypted message reaches
the other host, and verifies a queued guest action is discarded when revocation
causes the held state request to return unauthorized.

The room-switch visual probe initially reproduced 17 intermediate fill colors
across four room switches, while node identity and opacity remained stable.
Room selectors now omit color transitions and hover fills. The same probe
requires zero intermediate colors and no removed, dimmed or disabled selectors
while switching Room 1 and the second room under delayed state responses.

## Global pause during room navigation (0.5.0-rc.3)

Adding the pause control to the delayed-navigation probe reproduced 75 disabled
or dim samples, while the room selectors stayed stable. The pause button now
respects explicit busy state without inheriting room loading. Only global
availability can queue during foreground loading; room-scoped actions keep their
loading guards.

Formatting, Clippy, 73 Rust tests, 8 Node tests and 13 Python tests passed.
All 22 Chromium acceptance criteria passed on disposable native data. The probe
now requires zero dim/disabled pause samples across four delayed room switches.
An additional test holds a foreground room response, clicks pause, releases the
response, verifies exactly one pause POST and guest denial, then resumes and
checks guest access and browser-held keys still work. Production deployment is
separate from these results.

## PC-approved host recovery (0.5.0-rc.4)

One agent performed implementation and a separate functional QA pass. This is not
an independent security audit. All data, cookies and keys were generated for a
disposable native instance. No production conversation or host session was changed
by a test. A physical second-device browser session requires the owner's final pairing steps.

- Formatting and Clippy with warnings denied passed for UI, core, native and edge.
- 83 Rust tests passed: 58 existing core, 10 host-repair core, and 15 native tests.
- 8 Node WebCrypto/photo/integration tests passed.
- 31 Chromium acceptance criteria passed, including desktop and a fresh 390 x 844
  mobile profile with no old cookie or private key.
- The test reopened an existing owner link without an extra login or session,
  rejected a guest cookie as host reuse, retained pending enrollment through a
  server restart, rejected an incorrect comparison code, and approved exactly one
  replacement through the PC. The old Host 2 session was rejected and the count
  stayed at two hosts. Old E2EE text, photos and another room's content decrypted.
- A used handoff and the original owner link could not admit a third browser.
- Startup failure was visible and a reopened dialog ignored a stale close event.

The Worker shares core approval rules. Its cookie prefilter admits only the exact
public request/status pair; no owner endpoint is made public. The fresh handoff
HTML path is bounded and URL query rejection is unchanged. See HOST_RECOVERY.md.

## Public source preparation (2026-12-30)

After generic device labels replaced device-model wording, the same first-party
review reran the full check suite and all 31 real Chromium browser acceptance
criteria successfully. Desktop and mobile profiles used temporary data and
synthetic keys. This was not a physical-device test or an independent audit.
The CI workflow hardening is source-reviewed and locally checked; a new public
repository must run its own checks before its first release.
