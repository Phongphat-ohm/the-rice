# Data flow analysis

Load this file when tracing important workflows end-to-end.

## Only real workflows

Trace flows that exist in this repository. Do not document registration/payments/messaging because those are common product features.

## Trace shape

For each major workflow:

```text
INPUT
  → VALIDATION
  → TRANSFORMATION
  → BUSINESS LOGIC
  → STATE CHANGE
  → PERSISTENCE
  → EVENT / SIDE EFFECT
  → RESPONSE
```

Always add the **failure path**: validation fail, dependency fail, partial write, timeout.

## What to capture per flow

```text
FLOW NAME
Trigger (route, CLI, job, webhook)
Actor
Input shape and validation
Authorization check (where)
Stores read
Stores written
External calls
Response
Idempotency
Error behavior
Tests that cover it (or none)
```

## Side effects

Name them specifically: email send, queue enqueue, file write, cache invalidation, webhook emit. Cite the call site.

## Cross-flow coupling

Note when two flows share a file or lock (for example, both rewrite the same JSON document). That belongs in change-impact.

## Completeness

A flow with a UI handler but no route from the server entry is **incomplete**, not “notifications exist.” A flow with persistence but no read API is incomplete.

Label status using `project-state.md` vocabulary.
