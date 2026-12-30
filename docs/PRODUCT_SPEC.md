# Product scope

Lowkye is a small, self-hosted web chat managed by one host. The goal is simple, limited access for a few invited people.

## Current behavior

- Up to 10 rooms; at most 4 people per room, including the host.
- Separate access, history, guest names, and activity for each room.
- Two pinned host sessions. No automatic third session or replacement after enrollment.
- Single-use guest links for 1, 3, or 7 days. One guest session by default; a second device needs host approval and keeps the same deadline.
- Host-only invitations, member settings, session removal, recent activity, Reset, and Destroy.
- A minimal guest screen with chat and a request-deletion action.
- Literal text and static photos. No commands, arbitrary files, link-preview fetches, public media, or export API.
- Explicit E2EE activation for new content. Old history remains labeled. Two host browsers must pair first; there is no recovery code.

IMPLEMENTATION.md and E2EE.md describe the actual behavior and limits.

## Audience

Small personal or trusted groups that want their own host-controlled room. This is not yet a replacement for an organization-wide messenger or a high-availability collaboration service.

## Outside the current scope

Federation, phone/email registration, contact discovery, calls, push notifications, public channels, bots, SSO, passkeys, MFA, scheduled backups, automatic retention, completed migration tools, and automatic E2EE device recovery are not implemented.

## Design rules

The server checks authority; the browser cannot grant privileges. Expiration and revocation apply to every protected request. Invite redemption must stay single-use when requests arrive together.

Knowing a room ID must not grant access. Grants must not be reused across rooms. Names are not identity. A stolen invite can be redeemed by the wrong person first; share through a trusted channel.

Reset and Destroy affect active application state. They cannot recall received content or promise physical deletion of all copies. Document backup and provider retention limits.

## Public source

Distribute source and placeholder configuration only. Keep live credentials, data, personal details, and old development history out. Use a new non-fork repository. Choose a license before publication and preserve required third-party notices.

Publishing experimental source is not a claim of production readiness. Independent review, wider runtime testing, and fresh dependency checks remain separate work.

