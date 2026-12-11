# Repository analysis

Load this file when reconstructing anatomy, manifests, toolchains, workspaces, and language-agnostic layout.

## Do not assume JavaScript

Look for whatever manifests exist. Examples, not an exhaustive or required set:

| Ecosystem | Manifests / lockfiles |
| --- | --- |
| Node | `package.json`, `pnpm-workspace.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock` |
| Python | `pyproject.toml`, `requirements*.txt`, `Pipfile`, `poetry.lock`, `uv.lock` |
| Go | `go.mod`, `go.sum` |
| Rust | `Cargo.toml`, `Cargo.lock` |
| Java/Kotlin | `pom.xml`, `build.gradle*`, `settings.gradle*` |
| C# | `*.csproj`, `*.sln`, `nuget.config` |
| PHP | `composer.json`, `composer.lock` |
| Ruby | `Gemfile`, `Gemfile.lock` |
| Swift | `Package.swift`, `*.xcodeproj` |
| Dart | `pubspec.yaml`, `pubspec.lock` |
| C/C++ | `CMakeLists.txt`, `meson.build`, `Makefile` |
| Mixed / infra | `Dockerfile`, `docker-compose*.yml`, `*.tf`, Helm charts, Nix |

Absence of a Node manifest does not make the repo incomplete. Absence of *any* manifest is allowed; record how the project is actually built.

## Directory structure

Explain directories by **role**, not by listing names:

```text
PATH
Role in the system
What owns it
What it must not be confused with
```

Bad: `src/ components/ utils/`

Good: `src/api/handlers` — HTTP adapters for the task service; they call `src/services/tasks.py` and must not contain SQL.

## Module and package discovery

Identify:

- Applications (deployable units)
- Packages / libraries
- Shared kernels
- Services
- Infrastructure-as-code roots
- Generated trees
- Third-party / vendor trees

In a **monorepo**, DNA must distinguish:

```text
Repository
Application
Package
Service
Shared library
Infrastructure
```

Workspaces (npm/pnpm/yarn, Cargo workspace, uv workspace, Gradle multi-project, sln) are evidence of intended boundaries. Confirm with actual imports and CI jobs — a workspace member that nothing builds may be `POSSIBLY UNUSED` or experimental.

## Source vs config vs tests vs deploy

Classify every major path. Config includes compiler/bundler/linter/formatter/test runner files. Do not treat `eslint.config.js` as application architecture.

## Dependency manifests vs reality

For important dependencies, do not copy the manifest list into DNA as architecture.

Establish:

```text
DEPENDENCY
Why it exists (evidence: import or tool invocation)
Where it is used
How it is used
What functionality depends on it
Whether it is replaceable
What breaks if it disappears
Version / version constraints
Runtime vs build vs development vs optional
```

A declared dependency with no import, plugin reference, or CI use is `POSSIBLY UNUSED` or `UNKNOWN`, not “the stack includes X.”

## Build files

Find the commands the repo actually documents **and** the commands CI actually runs. If they disagree, `CONFLICT`.

Record exact commands when evidenced (`go test ./...`, `uv run pytest`, `dotnet build`). If only a Dockerfile `CMD` exists, that is the evidenced start command.

## Deployment files

Note hosting hints (Fly, K8s, Vercel, systemd units) as **evidence of intended deploy**, not proof the app is currently deployed. `DEPLOYED` requires stronger evidence (see `project-state.md`).
