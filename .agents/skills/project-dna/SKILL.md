---
name: project-dna
description: Deeply reconstruct an existing software repository and produce a source-grounded DNA.md containing its architecture, runtime behavior, data flows, dependencies, security boundaries, implementation state, invariants, technical debt, unknowns, contradictions, and project-specific operational knowledge. Use when an AI agent needs a comprehensive understanding of an unfamiliar codebase, when handing a project to another AI agent, or when creating or updating the project's DNA.md.
license: MIT
metadata:
  version: "0.1.0"
  author: sammadijaz
---

# Project DNA

Reconstruct what this repository **actually is** and write a source-grounded `DNA.md` that another coding agent can use as a durable mental model.

`DNA.md` is not a README, onboarding guide, marketing summary, or architecture guess from folder names.

## When to activate

Activate when the user asks to generate, update, rebuild, or refresh `DNA.md`, to reconstruct the project for another AI agent, or to produce a complete source-grounded codebase context document.

Do **not** activate for ordinary coding work: fixing an error, explaining one function, adding a feature, writing a README, reviewing a PR, or refactoring — unless the user also explicitly asks for full repository reconstruction.

## Core principles

1. **Repository over claims.** Implementation, schemas, tests, and infrastructure outrank README text and comments when they conflict. Evaluate evidence in context (a migration can outrank current application code for historical schema).
2. **Unknown is valid.** Never convert missing evidence into certainty. Never fill gaps from framework conventions, similar projects, or prior experience.
3. **Conflicts stay conflicts.** Record `CONFLICT` with both sides. Do not silently pick a winner.
4. **Semantic coverage, not linear dumps.** Account for every meaningful part of the repository. Do not sequentially ingest generated artifacts, vendor trees, minified bundles, or binaries.
5. **Project-specific statements only.** Name the actual systems, files, schemas, and behaviors. Generic filler is a failure.
6. **Read-only except `DNA.md`.** Do not refactor, delete, install arbitrary dependencies, or change application configuration unless the user separately asks.

## Safety

- Write or update `DNA.md` (default: repository root, unless the user specifies another path).
- Temporary analysis notes are allowed; delete them before finishing if the user did not ask to keep them.
- Never copy secret values from `.env`, key files, or credentials into `DNA.md`. Record variable **names** and purposes only.
- Never delete source because it looks unused.
- Do not run destructive commands, production deploys, or live exploits. Security work is repository-level observation.

## Modes

**CREATE** — If `DNA.md` does not exist: full reconstruction, then write the document.

**UPDATE** — If `DNA.md` exists: read it first. Compare against the repository. Investigate drifted areas. Preserve still-valid claims. Remove or mark stale claims. Record new unknowns and contradictions. Do not blindly regenerate from scratch unless the existing document is unusable.

If files, architecture, dependencies, schemas, APIs, services, deployment, or features changed, or prior DNA claims are unsupported:

```text
DNA DRIFT DETECTED
```

Explain what changed, then update the affected sections.

## Evidence vocabulary

Use these labels internally and in the document whenever a claim is not obvious from a cited artifact:

| Level | Meaning |
| --- | --- |
| `VERIFIED` | Directly confirmed by implementation, schema, config, test, or other authoritative artifact |
| `STRONGLY INFERRED` | Not explicit, but supported by multiple implementation artifacts |
| `INFERRED` | Reasonable reading of evidence, not directly established |
| `UNKNOWN` | Insufficient evidence |
| `CONFLICTING` | Repository sources disagree |
| `STALE` / `SUSPECTED STALE` | Docs or comments disagree with current implementation |

Never promote `UNKNOWN` or `INFERRED` to `VERIFIED`.

Read [references/evidence-model.md](references/evidence-model.md) when classifying non-trivial claims, contradictions, or stale documentation.

## Required vocabularies

**Project state** is not a synonym soup. Distinguish `CODE EXISTS`, `IMPLEMENTED`, `INTEGRATED`, `FUNCTIONAL`, `TESTED`, `DEPLOYED`, `PRODUCTION-READY`. Classify areas as complete, partial, incomplete, broken, experimental, legacy, deprecated, or unknown.

**Dead code:** `CONFIRMED UNUSED` / `LIKELY UNUSED` / `POSSIBLY UNUSED` / `ACTIVE` / `UNKNOWN`. Never say “this is dead code” without matching evidence.

**Performance:** `MEASURED` / `OBSERVED` / `SUSPECTED` / `UNKNOWN`. Do not invent bottlenecks.

**Marker status:** `ACTIVE` / `RESOLVED` / `STALE` / `UNKNOWN` for TODO/FIXME/HACK and related markers.

## Workflow

Do not write `DNA.md` until investigation has covered the repository. Copy this checklist and complete it.

```text
Project DNA progress:
- [ ] 1. Bound the repository and inventory contents
- [ ] 2. Classify files; achieve semantic coverage
- [ ] 3. Reconstruct entry points, architecture, dependencies
- [ ] 4. Reconstruct data model, persistence, important data flows
- [ ] 5. Reconstruct runtime, auth, APIs, externals, config
- [ ] 6. Reconstruct UI (if any), errors, tests, build, deploy
- [ ] 7. Analyze security observations, git history, markers, debt
- [ ] 8. Determine project state; build registers and maps
- [ ] 9. Generate DNA.md from the template
- [ ] 10. Self-audit against the repository; correct; finalize
```

### 1. Bound and inventory

Establish the workspace root, whether this is a monorepo, and which trees are in scope.

Read [references/investigation.md](references/investigation.md).

Inventory root files and directories. Classify: source, configuration, infrastructure, tests, documentation, generated, assets, data, tooling, legacy, unknown.

Skip linear reading of `node_modules`, `.git` objects, build output, minified bundles, binaries, caches, and temp files. Do inspect manifests, lockfiles (selectively), generated schemas/clients/config, migrations, and deployment artifacts that encode project-specific behavior.

### 2. Semantic coverage

Identify meaningful source, config, test, and infrastructure files. Use recursive listing, search, import/export tracing, call relationships, and symbol inspection. Read targeted files. Account for every meaningful area in the reconstructed model even if every line is not pasted into context.

For each meaningful file, internally establish purpose, imports/exports, callers, side effects, persistence, auth, and status. Do not dump that template into `DNA.md` for every file.

Read [references/repository-analysis.md](references/repository-analysis.md) when mapping anatomy, manifests, workspaces, and language-specific layout.

### 3. Architecture and dependencies

Identify every real entry point (web, API, CLI, worker, cron, webhook, serverless, mobile, test, build). Reconstruct runtime relationships from code, not folder names. Do not force a textbook architecture.

Read [references/architecture-analysis.md](references/architecture-analysis.md).

Map direct, internal, runtime, build, optional, and development dependencies by **role**, not by copying a manifest.

### 4. Data and flows

Read [references/data-model-analysis.md](references/data-model-analysis.md) and [references/data-flow-analysis.md](references/data-flow-analysis.md).

Reconstruct entities, schemas, migrations, DTOs, indexes, and relationships. Trace each major workflow that actually exists: input → validation → logic → persistence → side effects → response, plus failure paths.

### 5. Runtime, identity, APIs, externals, config

Read [references/runtime-analysis.md](references/runtime-analysis.md).

Reconstruct startup, request/user lifecycle, async/background work, shutdown.

Separately reconstruct authentication (“who are you?”) and authorization (“what can you do?”). Note where enforcement actually lives (client, server, database, third party).

Map APIs (internal and external), webhooks, and every external service with provider, operations, env vars (names only), and failure behavior.

Document configuration variables by purpose, required/optional, consumers, and behavior if missing. Never write secret values.

### 6. UI, failure, tests, build, deploy

Analyze UI only from existing screens, routes, and components.

Reconstruct error/failure behavior, including silent failures.

Read [references/testing-analysis.md](references/testing-analysis.md). A test framework is not coverage.

Reconstruct install/build/dev/test/lint/deploy commands **as evidenced**. Record `UNKNOWN` for environments you cannot establish.

### 7. Security, history, debt

Read [references/security-analysis.md](references/security-analysis.md).

Record observations with evidence, potential consequence, and what would verify them. Do not declare the application “insecure.”

If git is available, use history as supporting evidence: architectural shifts, abandoned work, long-lived TODOs. History is not automatic current truth.

Search TODO/FIXME/HACK/XXX/BUG/TEMP/DEPRECATED/NOT IMPLEMENTED and classify each marker. Classify unused-looking code with the dead-code vocabulary. Document evidenced technical debt and limitations only.

### 8. State, registers, maps

Read [references/project-state.md](references/project-state.md) and [references/uncertainty.md](references/uncertainty.md).

Build:

- Feature and completeness matrices from evidence
- Invariants, glossary, source-of-truth map
- Change-impact map and “if you change this” map for high-impact systems
- Agent safety boundaries
- **Unknowns register** (mandatory): question, evidence inspected, current understanding, confidence, what would resolve it
- **Contradictions register** (mandatory when any conflict exists)

### 9. Generate DNA.md

Read [references/output-schema.md](references/output-schema.md) and [templates/DNA.template.md](templates/DNA.template.md).

Write `DNA.md` at the project root unless the user specified another location.

Keep sections 1–58. If a section does not apply, write `N/A — [reason]`, do not delete the section silently.

Every meaningful statement must name this project’s actual systems. Include reconstruction confidence and DNA metadata. Never invent git hashes, timestamps, or file counts.

### 10. Self-audit

Before finishing:

1. **Coverage:** Can a new agent answer the identity, architecture, runtime, data, auth, API, config, persistence, test, deploy, state, invariant, and remaining-work questions from `DNA.md` plus the repo?
2. **Hallucination:** Every non-trivial claim is evidenced or labeled `INFERRED`/`UNKNOWN`.
3. **Contradiction:** Conflicts are registered, not smoothed over.
4. **Secrets:** No tokens, passwords, private keys, or `.env` values.
5. **Specificity:** No generic filler (“this project uses a database”) without naming the actual store and role.
6. **Safety:** Application source was not mutated.

Correct omissions, then finalize.

## Completion criteria

Stop only when:

- Investigation checklist is complete
- `DNA.md` exists at the agreed path
- Unknowns register is present
- Contradictions found are registered
- Metadata uses `UNKNOWN` rather than invented git data when git is unavailable
- Self-audit has been performed and corrections applied

## Gotchas

- README, comments, and folder names are hypotheses until implementation agrees.
- `CODE EXISTS` ≠ `FUNCTIONAL` ≠ `PRODUCTION-READY`.
- Client-side checks are not authorization.
- Manifest dependencies may be unused; unused-looking files may be entry points, reflection, or CI-only.
- Generated clients and schemas often matter; `node_modules` contents usually do not.
- Do not resolve conflicts by “what similar apps do.”
