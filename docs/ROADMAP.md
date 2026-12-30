# Roadmap

Milestones describe acceptance criteria, not promised dates.

| Milestone | Work | Done when |
| --- | --- | --- |
| 0.5.0-rc.1 | Version records, CI and deploy checks, release and hotfix procedure | Candidate PR passes checks; source and deployment records are separate |
| 0.5.0 | Confirm Rust UI, room isolation, pause and E2EE on the deployed candidate | Local checks and production smoke checks pass; exact tag and active deployment are recorded |
| 0.5.1+ | Small fixes from the confirmed stable baseline | Each fix has a patch version, regression check, PR and rollback note |
| 0.6.0 | Self-host installation and operations | Clean local/VPS installation, Docker runtime, upgrade and recovery instructions tested on disposable data |
| Public source | Clean source repository and basic English documentation | Owner selects a license; source/privacy checks pass; clean history is reviewed |

Host repair is implemented in 0.5.0-rc.4: a surviving host approves the other
browser slot. Physical second-device browser acceptance remains an owner pairing step.

Open technical work: full source commit identity in the host UI; reproducible release
artifacts; deployment status reporting; measured dependency and resource budgets;
upgrade compatibility tests. No recovery code is planned. Do not change browser
key storage or database formats as an incidental UI or hotfix change.

Keep the current repository private. A later public source repository must have
clean history and no live deployment configuration.
