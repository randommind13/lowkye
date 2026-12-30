# Related projects

Research date: 2026-12-29. Sources are the projects' own documentation. This is a product comparison, not a security ranking or a complete market survey.

Self-hosted messaging is not new. Lowkye combines familiar ideas in a narrow workflow: one host, small private rooms, browser invitations, strict session limits, and optional E2EE for new content.

| Project | What it offers | Different focus |
| --- | --- | --- |
| [Snikket](https://snikket.org/) | Personal messaging for small groups, invitation links, group chat, calls, and self-hosting | A broader service with accounts, apps, and an interoperable network; close to the small-group hosting goal |
| [Chitchatter](https://github.com/jeremyckahn/chitchatter) | Encrypted, peer-to-peer, ephemeral browser chat; self-hosting supported | Close to the browser-link experience, but not Lowkye's persistent host-managed snapshot model |
| [SimpleX Chat](https://simplex.chat/en/messaging/) | No user profile IDs, one-time connection links, encrypted delivery, self-hostable servers | A different network and client model; Lowkye does not claim its metadata privacy or protocol properties |
| [Element / Matrix](https://element.io/en/server-suite) | Self-hosted Matrix communications, clients, rooms, federation, and organizational deployment options | A much broader communications stack |
| [hack.chat](https://github.com/hack-chat/main) | A minimal, accountless, logless service that can be self-hosted | Similar simplicity, but a different access and persistence model; no E2EE claim is made here for hack.chat |

## A clear description

> A small, self-hosted web chat. One host manages private rooms, short-lived guest links, and a limited number of browser sessions.

"Mini OTT" is a useful informal description. For a README, "self-hosted private room chat" is clearer and does not suggest calls, federation, mobile apps, or enterprise support.

This combination may serve a narrow audience. The research does not establish that nobody has built the same combination, or that Lowkye is safer than existing alternatives. Its custom E2EE key-distribution design needs independent review.
