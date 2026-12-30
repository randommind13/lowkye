# Changelog

Versions before this file were not tagged consistently. Do not infer a release
from the old shared package version, 0.4.0.

## 0.5.0-rc.4 — release candidate

- Add PC-approved repair of the other host browser after cookie/site-data loss.
  Keep two device records, require the current PC session and owner proof, use a
  five-minute single-use handoff, and compare the particular device request code.
- Rewrap the existing E2EE master in the PC browser for the approved replacement;
  preserve room history and reject the old host session.
- Resume existing host cookies when reopening their owner link. Show the UI version
  on the host entry screen, handle credential fragments in an already open tab,
  and show a clear error when browser startup fails.
- Keep public handoff paths narrowly scoped in both native and Worker adapters.

## 0.5.0-rc.3 — release candidate

- Keep the host instance pause button enabled and opaque during room navigation.
  A global pause selected during a room load is queued, not silently ignored.
  Explicit writes still retain their busy guard.

## 0.5.0-rc.2 — release candidate

- Remove room selector fade and hover color flashes when switching rooms.
- Separate background refresh from foreground loading so visible controls do not
  dim on each poll. Serialize an action selected during a refresh instead of
  silently ignoring it. Keep foreground navigation and writes guarded.
- Show the frontend version in host room management.
- Expand browser regression coverage across repeated polling cycles and queued actions.

## 0.5.0-rc.1 — release candidate

- Rust/Leptos browser interface with the existing browser key storage.
- Host-controlled instance pause and resume.
- Disable common photo drag and save gestures. Screenshots and copying remain possible.
- Stable room buttons during polling and a host back-to-rooms picker.
- Release records, pre-deploy checks, and a release/hotfix procedure.

This candidate is not a confirmed production release. See docs/RELEASES.md.
