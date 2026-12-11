# Architecture analysis

Load this file when reconstructing architecture, module relationships, runtime/service boundaries, coupling, and high-impact systems.

## Reconstruct runtime relationships

Do not describe architecture from directory names alone.

Determine what actually talks to what at runtime:

- Process boundaries (web, worker, cron, CLI, mobile, edge)
- Network boundaries (public HTTP, internal RPC, DB, queues)
- Trust boundaries (browser, server, third-party, admin)

Map **only structures that exist**. Do not force Clean Architecture / MVC / hexagonal layering onto a script.

Document deviations from any architecture the README claims.

## Suggested maps (use if they fit)

User-facing systems often look like:

```text
User → Client → UI/state → Service/API → Business logic → Validation → Persistence → External services
```

Some backends look like:

```text
Client → Authentication → Gateway → Controllers → Services → Repositories → Database
```

If the repo is a CLI, library, firmware image, or IaC-only repo, draw the map that matches **this** system.

## Module relationships

For each major module/package:

```text
MODULE
Responsibility
Public surface (exports, routes, CLI commands)
Depends on
Used by
Data it owns
Side effects
Deployed with
```

Distinguish shared libraries from applications. A package imported by two apps is a high-impact coupling point.

## Dependency graph

Include:

- Internal module graph (who imports whom)
- Process/service graph
- External service graph
- Build-graph couplings (codegen, proto compilation)

Call out cycles, god modules, and “everything imports utils.”

## High-impact systems

Treat these as high-impact when they exist:

- Authentication and session issuance
- Authorization / tenancy / ownership
- Payments, billing, entitlements
- Database schema and migrations
- Public API contracts
- Webhooks
- Secret loading and crypto
- Production infrastructure and DNS
- Shared identity types

For each, seed the change-impact record:

```text
COMPONENT
depends on
used by
mutates
reads
calls
exposes
can break
```

## “Do not touch casually”

List systems where careless edits cascade. Explain **why**, with evidence.

Examples of why (only if true here): payment webhooks mutate entitlement records; auth tokens are consumed by every handler; migrations are forward-only in CI.

## Coupling notes for future agents

State what can change locally vs what requires coordinated changes (API + client + schema + tests).

If rationale for a major decision is not in comments, commits, or docs:

```text
RATIONALE: UNKNOWN
```

Never invent historical motivations.
