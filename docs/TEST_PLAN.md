# Test plan

Use temporary stores or a separate disposable test instance. Never run deletion tests against a real conversation.

| Area | Expected behavior |
| --- | --- |
| Access | Anonymous requests fail; guests cannot call host APIs or inspect others' sessions |
| Invitations | Single use, correct deadline, one session after concurrent redemption |
| Devices | Two pinned host sessions; one guest device by default; explicit second guest device |
| Rooms | Separate access and history; resetting one preserves another |
| Revocation | Old sessions and links stop working; E2EE membership changes require rekeying |
| Content | Text is inert; invalid photos fail; media requires authorization |
| E2EE | Pairing, fingerprint checks, key persistence, encrypted transfer, and plaintext rejection |
| Limits | Rate, input, storage, and image failures do not commit partial state |
| Reset | Correct proof, new epoch, cleared content, preserved host sessions and key vault |
| Storage | Restart, corrupt state, reset-intent recovery, and trusted-proxy handling |
| Release | No private files or old history; safe paths; matching hashes; generic commit identity |

## Commands

```bash
bash scripts/check.sh
python3 -m unittest discover -s scripts -p test_privacy.py
python3 scripts/privacy_check.py
cargo audit
```

The main script needs Rust, the Wasm target, and Node.js with WebCrypto support. Python checks use only the standard library. Release checks do not replace Rust tests or an audit.

## Remaining work

Independent review, broad fuzzing, load/concurrency testing across hosts, real browser/device testing, Docker/ARM64 execution, and complete operator recovery procedures need more validation. An API test cannot prove forensic erasure.

Do not reuse a historical test count as proof for a new build. Report the checks actually run for each change.

