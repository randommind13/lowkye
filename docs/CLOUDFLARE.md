# Deploy Rust to your own Cloudflare account

This path uses Workers Builds, D1 and a private R2 bucket. The GitHub connection
does not give a chat assistant access to Cloudflare settings, secrets or storage.
Keep builds disabled until the setup below is complete.

## Storage and authority

Create one D1 database (for example lowkye) and execute drizzle/0000_lowkye.sql
once in its Console. Do not execute schema/reset commands against an existing room.
Create a private R2 bucket (for example lowkye-private). Do not enable public
bucket access. R2 activation requires a subscription; included usage is not a
guarantee of zero billing. The account owner handles any subscription checkout.

Add these non-secret BUILD variables in Worker Settings > Builds:
CHAT_WORKER_NAME (must match the existing Worker),
CHAT_ORIGIN (exact HTTPS origin, no trailing slash),
CHAT_D1_DATABASE_ID (the database UUID),
CHAT_D1_DATABASE_NAME (default lowkye),
CHAT_BUCKET_NAME, CHAT_OWNER_NAME (default owner).

Generate a NEW 32-byte owner capability locally. Never paste it into GitHub,
build variables, logs or a shortener. Python example:
```python
import base64, hashlib, secrets
token = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip("=")
print("Owner capability (save privately):", token)
print("ROOT_TOKEN_HASH:", base64.urlsafe_b64encode(hashlib.sha256(token.encode()).digest()).decode().rstrip("="))
```
In the Worker runtime Variables and secrets, add ROOT_TOKEN_HASH as a Secret
with only the 43-character URL-safe base64 digest without padding (not hex). Do not add the raw token.
Owner URL is your origin + /host#key= + your privately saved token.
There is no shared/default owner capability in this repository.

## Build settings

Root directory: /
Build command: bash scripts/build-cloud.sh
Deploy command: bash scripts/deploy-cloud.sh

The build installs the official Rust toolchain if missing and worker-build 0.10.0.
The deploy command generates ignored wrangler.json from build variables. It keeps
existing runtime vars/secrets, disables preview URLs and automatic observability,
and declares the DB/BUCKET bindings. Build credentials must permit deployment
and binding the selected resources. Never put Cloudflare API tokens in source.

After storage, runtime secret and build variables exist, enable builds and retry
a build (or push a commit). Inspect build logs, then verify /api/health, anonymous
API denial, owner authentication, guest invitation and sending messages.

This creates a NEW room. Existing chat history on other hosts is not imported.
Do not reset any existing room as a deployment test. Cloud reset deletes active
objects/rekeys logical state, but cannot erase provider backups, downloaded data
or certify physical bit erasure. Current dependency warnings and audit limits
remain documented in RUST_SECURITY_REVIEW.md.

## First Git build

Dashboard variable/secret edits create Worker versions, not Git builds. Once
setup is complete and Disable builds is OFF, push to the connected production
branch to trigger the first Git build. A Ready dashboard version alone does not
prove that Rust was built or deployed. Inspect the Git build log and health
response before using the room. Keep the owner capability private when sharing
logs or screenshots.

## Correcting a hexadecimal digest

The Rust core hash() uses URL-safe base64 without padding of SHA-256, not
hexadecimal SHA-256. A 64-character hex digest in ROOT_TOKEN_HASH will reject
an otherwise correct owner capability. Decode that hex digest to 32 bytes,
then base64url-encode without padding and update the runtime secret. Preserve
the existing owner URL; do not generate a new capability or reset storage.
