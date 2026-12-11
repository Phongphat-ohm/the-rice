# Runtime analysis

Load this file when reconstructing startup, request/user lifecycle, background work, shutdown, async behavior, and performance observations.

## Entry points

Identify every real entry:

- Web/UI
- HTTP/API server
- CLI
- Worker / consumer
- Cron / scheduler
- Webhook receiver
- Serverless / edge handler
- Mobile app entry
- Browser extension scripts
- Test runners
- Build/codegen entry

For each:

```text
ENTRY POINT
Location
Triggered by
Initialization sequence
Dependencies initialized
Configuration loaded
Authentication (if any)
Primary responsibilities
Downstream systems
Shutdown behavior
Failure behavior
```

## Startup and initialization

Trace from process start:

1. Config/env load
2. Logging
3. Database/cache connections
4. Client SDK init
5. Route/plugin registration
6. Listen / poll / run

Note order. Note what happens if a dependency is missing (crash, degrade, ignore).

## Request and user flows

For request-driven systems, reconstruct the actual pipeline (middleware, auth, routing, handler, response). Cite files.

For user flows, only document flows that exist in code (login, create resource, etc.).

## Async and concurrency

Inspect promises/async, threads, queues, workers, timers, polling, websockets, streams, and jobs.

Answer:

```text
What happens asynchronously?
What can run concurrently?
What can race?
What is retried?
What is idempotent?
What can execute twice?
What happens after a partial failure?
```

Do not assume a queue exists because a `jobs/` folder exists — open the files.

## Shutdown

Document signal handling, connection close, in-flight request behavior if evidenced. Otherwise `UNKNOWN`.

## Performance vocabulary

```text
MEASURED    — numbers exist in the repo (benchmarks, APM configs with recorded baselines)
OBSERVED    — the code clearly does N sequential calls, unbounded reads, etc.
SUSPECTED   — possible issue, not demonstrated
UNKNOWN     — no basis
```

Example:

```text
OBSERVED: list_tasks reads the entire tasks.json and filters in process (store.py).
Not proven: this is a production bottleneck.
```

Do not invent latency, RPS, or “this will not scale.”

## State at runtime

Identify client stores, server sessions, caches, and DB as runtime state. Record source of truth, invalidation, and race notes. Framework defaults are not project facts unless the code uses them.
