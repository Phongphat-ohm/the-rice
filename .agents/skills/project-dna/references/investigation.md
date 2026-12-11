# Investigation

Load this file when beginning repository reconstruction: inventory, classification, semantic coverage, and file-policy decisions.

## 1. Establish boundaries

Determine:

- Workspace / repository root
- Whether git is available (`git rev-parse --show-toplevel` if the environment has git)
- Whether this is a single app, a monorepo, a workspace, or mixed
- Which trees the user included in scope (default: entire repository)

If multiple roots exist (nested git, submodules, vendored apps), name them. Do not silently analyze only the first app you notice.

Record `UNKNOWN` for git revision/branch when git is unavailable. Do not invent hashes.

## 2. Inventory

Do not rely solely on a `tree` command. Combine:

- Recursive file listing (respecting ignore patterns where tools provide them)
- Root manifests and lockfiles
- CI, Docker, IaC, and deploy directories
- Search for entry-like names (`main`, `index`, `app`, `server`, `cmd`, `worker`, `lambda`, `manage.py`, `wsgi`, `asgi`)
- Search for config globs (`*.yml`, `*.yaml`, `*.toml`, `*.ini`, `*.json`, `Dockerfile*`, `*.tf`, `*.bicep`)

The inventory must distinguish:

```text
Source
Configuration
Infrastructure
Tests
Documentation
Generated
Assets
Data
Tooling
Legacy
Unknown
```

## 3. Semantic coverage

**Requirement:** every meaningful part of the repository must be accounted for in the reconstructed understanding.

That is **not** “paste every file into context.”

Meaningful parts typically include:

- Application and library source
- Entry points and wiring (DI, routers, plugin registration)
- Schemas, migrations, protobufs/OpenAPI, generated clients that the app imports
- Tests, fixtures, factories
- Deploy/CI/IaC
- Config and env templates
- Scripts that the project actually runs

Technique:

1. List files and classify.
2. Read targeted files (entry points first, then imported modules).
3. Trace imports/exports, call sites, and inversion-of-control registration.
4. Search for symbols, routes, env var names, SQL/table names, and TODO markers.
5. Use AST or language servers if available; grep if not.
6. After tracing, list areas still unaccounted for and inspect them.

For each meaningful file, internally capture:

```text
PATH, TYPE, ROLE, PURPOSE, OWNED DOMAIN
INPUTS, OUTPUTS, IMPORTS, EXPORTS, DEPENDENCIES
SIDE EFFECTS, PERSISTENCE, EXTERNAL SERVICES
AUTHORIZATION, ERROR HANDLING, ASYNC, STATE, CONFIGURATION
CALLERS, CONSUMERS, RELATED FILES
CURRENT STATUS, RISKS, NOTES
```

Do not dump this block into `DNA.md` for every file. Use it to prevent blind spots.

## 4. Generated, vendor, lockfile, and binary policy

These are **not** equivalent to application source.

| Kind | Default | Inspect when |
| --- | --- | --- |
| `node_modules/`, vendor language package dirs | Skip contents | A project-local patch or unusual binary lives there |
| `.git/` objects | Skip | History commands (`log`, `blame`) are enough |
| Build output (`dist/`, `build/`, `.next/`, `target/`, `out/`) | Skip linear read | You need to confirm what the build actually emits |
| Minified/bundled JS, compiled `.class`/`.pyc` | Skip | No source map / source available and behavior is otherwise unknown |
| Lockfiles | Do not dump | Version pins, unexpected packages, or conflict with the manifest matter |
| Vendored third-party source | Sample, do not reconstruct as first-party | The app patches it or depends on local edits |
| Binaries, images, videos, large assets | Skip bytes | Filenames, referenced paths, and config matter |
| Caches, temp, coverage artifacts | Skip | — |
| `.env` | **Do not copy values** | Names of variables; prefer `.env.example` |
| Generated API clients, protobufs, Prisma/ORM clients, GraphQL types | Inspect | They define the contract the app compiles against |
| Generated config (e.g. rendered K8s from Helm) | Inspect if present in-repo | They may be the real deploy truth |
| Migrations | Inspect | Often the best historical schema evidence |

Lockfiles can matter for: exact versions in production, presence of unexpected packages, or disagreement with the manifest (`CONFLICT` if they disagree about a critical dependency).

## 5. Test and infrastructure discovery

Find tests by directory names, config (`pytest.ini`, `pyproject.toml`, `jest.config.*`, `*test.go`, `*_test.rs`, `*.spec.ts`), and CI jobs that run them.

Find infrastructure by: Dockerfiles, compose files, Terraform/Pulumi/Bicep/CloudFormation, Kubernetes/Helm, GitHub Actions/GitLab CI, serverless configs, Procfiles, nix flakes, Makefiles.

## 6. Git history as evidence

If git is available, inspect:

- Recent commits on the default branch
- Large historical refactors, dependency additions/removals
- Commit messages mentioning auth, payments, schema, “temp”, “hack”
- Files that have not been touched in a long time but are still imported
- TODO comments that have survived many commits

Git is **supporting** evidence. A historical implementation may no longer be current. Label stale history as `STALE` when the tree disagrees.

## 7. Marker search

Search (case-insensitive where appropriate) for:

```text
TODO, FIXME, HACK, XXX, BUG, TEMP, TEMPORARY
WORKAROUND, DEPRECATED, REMOVE, REVISIT, LATER
NOT IMPLEMENTED
```

Do not copy the list blindly. For each hit, determine whether the issue still exists. Classify `ACTIVE`, `RESOLVED`, `STALE`, or `UNKNOWN`.

## 8. Dead and legacy code

Look for unused files, unused exports, unreachable branches, duplicate implementations, commented-out code, obsolete env vars, and leftover dependencies.

Classify with:

```text
CONFIRMED UNUSED
LIKELY UNUSED
POSSIBLY UNUSED
ACTIVE
UNKNOWN
```

`CONFIRMED UNUSED` requires strong evidence (no imports, no reflection/string references, no CI/docs/scripts invoking it, no plugin registration). Dynamic loading, DI containers, and framework file-based routing make confirmation hard — prefer `LIKELY`/`POSSIBLY`/`UNKNOWN`.

Never delete unused-looking code as part of this skill.

## 9. Coverage exit check

Before leaving investigation:

- Every top-level directory is classified
- Every app/package in a workspace is named
- Entry points are listed or explicitly `UNKNOWN`
- Generated/vendor trees are identified and not mistaken for first-party architecture
- You can name what you have **not** read and why
