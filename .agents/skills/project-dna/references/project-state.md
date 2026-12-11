# Project state

Load this file when classifying completeness. These words are not synonyms.

## Implementation depth

| Term | Meaning |
| --- | --- |
| `CODE EXISTS` | Files or symbols are present |
| `IMPLEMENTED` | Logic for the behavior exists in source |
| `INTEGRATED` | Wired to an entry point, UI, job, or API the runtime can reach |
| `FUNCTIONAL` | Evidence it can work (tests, complete path, no obvious missing dependency) |
| `TESTED` | Automated tests exercise the path |
| `DEPLOYED` | Evidence of a deploy pipeline **and** that this component is included, or other strong deploy evidence |
| `PRODUCTION-READY` | `FUNCTIONAL` + `TESTED` (or equivalent operational evidence) + no blocking known defects on that path — still not a guarantee |

A feature can be `IMPLEMENTED` but not `INTEGRATED` (dead route, unused module). A feature can be `INTEGRATED` but not `FUNCTIONAL` (handler raises `NotImplementedError`).

## Area status

Classify major areas as:

```text
COMPLETE
FUNCTIONAL
PARTIALLY FUNCTIONAL
INCOMPLETE
BROKEN
EXPERIMENTAL
LEGACY
DEPRECATED
UNKNOWN
```

`COMPLETE` requires evidence, not optimism. Prefer `FUNCTIONAL` or `PARTIALLY FUNCTIONAL` when tests or production proof are missing.

## Completeness matrix fields

For every major system:

```text
PLANNED
IMPLEMENTED
CONNECTED
TESTED
DEPLOYED
VERIFIED
```

`VERIFIED` means you have evidence beyond code existence (passing tests you ran, or equivalent).

## Feature matrix

Build a table of real features only. Columns such as: implementation, UI, backend, persistence, external service, tests, status, confidence.

If README lists a feature the code lacks, the matrix follows the **code** and the contradiction register follows the README.

## Git and ops

Do not mark `DEPLOYED` because a `Dockerfile` exists. That is `CODE EXISTS` for deploy config.

Do not mark `DEPRECATED` unless annotations, comments, or removal from the live graph support it.
