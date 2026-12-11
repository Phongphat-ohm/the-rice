# Security analysis

Load this file when reconstructing authentication, authorization, secrets handling, and trust boundaries.

This is **repository-level observation**, not a penetration test. Do not run exploits, attack staging/production, or claim a full security audit occurred.

## Distinguish authn and authz

```text
Authentication: who are you?
Authorization: what are you allowed to do?
```

Reconstruct each from code:

- Identity provider (first-party, OAuth, SSO, none)
- Session/token mechanism and storage
- Refresh, logout, expiry
- Password hashing (algorithm if evidenced)
- Roles, permissions, ownership
- Middleware / gates / row-level rules
- Client-side vs server-side vs database-side vs third-party enforcement

Never assume client-side checks are security.

## Secrets

- List environment variable **names** used for secrets
- Note if secrets appear committed (observation + path). Do **not** paste values into `DNA.md`
- Prefer `.env.example` over `.env`
- If `.env` is present, do not reproduce its contents

## Webhooks, uploads, APIs

Observe, with citations:

- Webhook signature verification or lack of it
- Upload type/size checks
- Injection-prone string assembly (SQL, shell, HTML)
- CSRF/CORS configuration if present
- Public vs authenticated routes

## Observation format

Do not write “this application is insecure.”

```text
Observation:
Authorization for delete_task appears to compare only the provided user_id
from the request body.

Evidence:
handlers.py:delete_task

Potential consequence:
A caller who can reach the handler could operate on another user's task
if no other check exists.

Verification:
Inspect whether store.py or middleware binds tasks to the session user.
```

Use:

```text
OBSERVATION
EVIDENCE
IMPACT
CONFIDENCE
```

Do not claim a vulnerability unless the code path is evidenced. Missing server-side checks are observations.

## Trust boundaries

Draw them:

- Browser / untrusted client
- Server process
- Data store
- Third-party APIs
- Admin channels

State what each boundary is trusted to do **according to the code**.
