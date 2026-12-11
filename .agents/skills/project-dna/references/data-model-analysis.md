# Data model analysis

Load this file when reconstructing entities, schemas, persistence, relationships, and validation.

## Find the model

Look in:

- Database schemas and migrations
- ORM models
- SQL/DDL
- JSON/YAML document shapes
- Protocol buffers / GraphQL / OpenAPI
- Type/interface definitions used at boundaries
- Local files (JSON/SQLite) used as stores
- Caches and search indexes
- Event payloads

Migrations may describe **historical** structure more accurately than current models. If they disagree, record `CONFLICT` and say which the runtime code writes today.

## Per important entity

```text
ENTITY
Purpose
Source of truth
Storage
Fields and meanings
Required / optional / defaults
Validation
Relationships
Indexes
Created by / updated by / deleted by
Consumers
Mutation paths
Read paths
Security (who can read/write)
Known inconsistencies
```

## Relationships

Document foreign keys, references, denormalized copies, and derived data. If there is no database, say so and describe the actual store.

## DTOs vs persistence

Separate:

- Wire formats (HTTP JSON, events)
- Domain objects
- Persistence records

If they share a type, note the coupling.

## Indexes and queries

Do not only list tables. Inspect how the application queries (full scans, filters in memory, ORM `include`, raw SQL). Unindexed filters are `OBSERVED` performance notes, not proof of a production incident.

## Validation

Find validators at HTTP edges, schema libraries, DB constraints, and client forms. Note gaps: client-only validation is an observation for the security section, not a completed authorization story.

## Persistence mechanics

Determine:

- Technology
- Connection / credentials source (names only)
- Transactions
- Consistency
- Pagination
- Caching in front of the store
- Multi-tenant isolation (if any)

If persistence is “a JSON file in the working directory,” write that. Do not upgrade it to “a database.”
