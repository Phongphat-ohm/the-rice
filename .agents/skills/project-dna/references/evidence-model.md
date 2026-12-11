# Evidence model

Load this file when classifying claims, resolving (or refusing to resolve) conflicts, or deciding whether documentation is stale.

## Levels

### VERIFIED

Directly confirmed by an authoritative repository artifact:

- Application source that implements the behavior
- Schema, migration, protobuf, or OpenAPI that the build uses
- Configuration the runtime actually loads
- Tests that execute the behavior (tests prove intent to exercise it, not production success)
- Deployment/infra files that would run if that pipeline is used

Cite the artifact (path + symbol or key).

### STRONGLY INFERRED

Not written down as a claim, but multiple independent implementation artifacts agree (for example: route exists, service method exists, test hits the route, schema has the table).

### INFERRED

A reasonable interpretation of limited implementation evidence. One artifact, or a chain with gaps.

### UNKNOWN

The repository does not contain enough evidence. Use the sentence form:

```text
UNKNOWN — repository evidence is insufficient.
```

### CONFLICTING

Two or more artifacts disagree. Use:

```text
CONFLICT — [source A] says X; [source B] says Y.
```

Keep both sides. You may state which source is **currently executed** if you can point to the runtime path. That does not delete the conflict.

### STALE / SUSPECTED STALE

Documentation, comments, or older code appear inconsistent with current implementation.

```text
STALE — README claims Firebase Auth; runtime uses session cookies issued in auth.py.
```

## Promotion rules

Never silently convert:

```text
UNKNOWN → VERIFIED
INFERRED → VERIFIED
```

A second artifact can justify upgrading `INFERRED` → `STRONGLY INFERRED` or `STRONGLY INFERRED` → `VERIFIED`. Write why.

## Evidence hierarchy (default)

```text
Actual implementation
        ↓
Configuration / schemas / tests / infrastructure
        ↓
Git history
        ↓
Documentation
        ↓
Comments
        ↓
Assumptions
```

Do not oversimplify:

- A **migration** may be more authoritative about historical schema than current ORM models.
- A **deploy manifest** may be more authoritative about production hostnames than `.env.example`.
- A **failing test** may prove intended behavior that is not currently functional.
- **Comments** that match the code they sit on can be useful; comments that contradict the code are `STALE` or `CONFLICTING`.

The rule that must not be broken: **do not blindly trust README files or comments when implementation contradicts them.**

## What must never be used as evidence of project fact

- Generic language/framework conventions
- “Projects like this usually…”
- Filename or folder-name guesses without opening the file
- Package name guesses (`stripe` in a lockfile ≠ payments are implemented)
- The agent’s prior experience with similar apps
- TODO wording alone (the TODO may be stale)

## Confidence

Reconstruction confidence in `DNA.md` must be justified by coverage and evidence quality, not by how complete the prose feels.

Use qualitative labels (`HIGH` / `MEDIUM` / `LOW`) per area, tied to:

- How much of that area’s source you inspected
- Whether runtime/deploy evidence exists
- Number of unknowns and conflicts in that area

Do not assign `HIGH` because the write-up is long.

## Documenting claims in DNA.md

Prefer:

```text
[VERIFIED] Tasks are stored in data/tasks.json via store.save_task in store.py.
```

When a paragraph would be unreadable with labels on every clause, label the section and cite files for non-obvious claims. Always label `UNKNOWN`, `CONFLICT`, `STALE`, and `INFERRED` explicitly.
