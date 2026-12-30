#!/usr/bin/env python3
"""Generate deployment configuration from non-secret build variables."""
import json, os, pathlib, re, uuid
def config(env):
    name = env.get("CHAT_WORKER_NAME", "").strip()
    origin = env.get("CHAT_ORIGIN", "").strip()
    bucket = env.get("CHAT_BUCKET_NAME", "").strip()
    database = str(uuid.UUID(env.get("CHAT_D1_DATABASE_ID", "")))
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,62}", name):
        raise ValueError("Invalid CHAT_WORKER_NAME")
    if not re.fullmatch(r"https://[a-z0-9.-]+", origin):
        raise ValueError("CHAT_ORIGIN must be an HTTPS origin without a trailing slash")
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{1,61}[a-z0-9]", bucket):
        raise ValueError("Invalid CHAT_BUCKET_NAME")
    return {"name":name,"main":"crates/edge/build/index.js",
        "compatibility_date":"2026-12-01","workers_dev":True,"preview_urls":False,
        "vars":{"CHAT_ORIGIN":origin,"OWNER_NAME":env.get("CHAT_OWNER_NAME","owner")},
        "d1_databases":[{"binding":"DB","database_name":env.get("CHAT_D1_DATABASE_NAME","lowkye"),"database_id":database}],
        "r2_buckets":[{"binding":"BUCKET","bucket_name":bucket}],
        "observability":{"enabled":False}}
if __name__ == "__main__":
    try:
        payload=config(os.environ)
    except (ValueError,KeyError):
        raise SystemExit("Missing/invalid cloud build variables; see docs/CLOUDFLARE.md")
    pathlib.Path("wrangler.json").write_text(json.dumps(payload,indent=2)+"\n")
