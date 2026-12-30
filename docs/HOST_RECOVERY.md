# Restore a host browser

Use this when one host browser loses its cookie or site data. Keep the other host
browser open. The application keeps two trusted browser slots. Browser slots are
not hardware attestation: a browser name or IP address is not identity proof.

## Steps

1. On the PC that is still signed in, refresh the app and open room management.
2. Open **Ghép lại thiết bị host**. Enter the original owner key or complete owner
   link in the password field. Do not send it through chat, email, or an issue.
3. Create a handoff link. Open it in a normal mobile browser tab on the Host 2 within five
   minutes. The special entry path loads a fresh document even from an old tab.
4. On the Host 2, press **Yêu cầu ghép lại host**. It generates or reuses a local
   non-extractable device key and displays a comparison code. It cannot read rooms yet.
5. Type the code shown on the Host 2 into the PC approval field. Check the code on
   the actual Host 2, not an old screenshot or a stored code. Approve the replacement.
6. The Host 2 opens the app. Its new session replaces the other host slot. The PC
   stays signed in, the old Host 2 session stops working, and the host limit stays two.

The original owner link alone cannot replace a pinned session. A handoff link
alone cannot grant host access. A wrong code, expired request, wrong approving
session, or changed candidate must fail. Cancel a pending request if the wrong
browser receives it, then generate a new link. Approved sessions are not undone
by cancelling an already completed request.

## Sessions, device records and keys

Deleting a session ends that login. A trusted device record keeps the slot identity
and public key. Restoring a login requires approval from the surviving host; it is
not automatic authentication based on a device label, browser string, or IP.

The applicant receives a new HttpOnly cookie in a pending state. It becomes a host
only after approval. The comparison code binds the candidate public key, its
particular session request, and the owner vault. The handoff URL carries an anchor
for the vault checked by the PC. It never carries the owner master key. Handoff
secrets are stored as hashes; requests expire after five minutes.

For E2EE, the PC must still hold its working private key. It verifies its existing
vault, unwraps the owner master only in browser memory, and wraps it for the
approved Host 2 public key. The server receives only the encrypted wrapper. The
vault identity, check, room keys and history stay the same. No recovery code or
server-readable master key is added.

Clearing all site data can delete IndexedDB keys as well as cookies. Losing both
browsers' keys without a recovery code can make old encrypted content unreadable.
Restoring a cleared browser is not full cryptographic recovery from a stolen
owner master key; that requires an explicit key-rotation procedure.

Guest recovery is separate. A guest that loses its session needs a new guest invite
from the host. A guest cannot start or approve host repair.

## Compatibility and verification

Old snapshots default to no device records and no pending request. Device records
are initialized from the existing pinned slots during an authenticated, step-up
confirmed start. Reset/destroy preserve trusted host slots and cancel pending
requests. Offline operator recovery clears these records together with old sessions.

Native and Worker adapters use the same core approval rules. The Worker permits
only the two exact public handoff endpoints through its cookie prefilter; the core
still checks the handoff secret or candidate cookie. Other owner APIs keep their
normal host authorization. URL query parameters remain rejected.

Validation must include an empty mobile browser profile, pending-state restart,
incorrect comparison code, E2EE history in multiple rooms, old-session rejection,
replay, and the two-host cap. Chromium mobile viewport tests are not a claim that a
physical second-device browser installation was remotely tested.
