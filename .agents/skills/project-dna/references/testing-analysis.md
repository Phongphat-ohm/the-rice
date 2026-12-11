# Testing analysis

Load this file when reconstructing the test system and coverage of critical paths.

## Discover

Find frameworks, directories, naming conventions, CI test jobs, and config (`pytest`, `go test`, `cargo test`, `dotnet test`, Jest/Vitest, etc.).

Classify:

- Unit
- Integration
- End-to-end
- Component / UI
- Contract
- Manual / missing

## What tests prove

A test file proves the authors intended to exercise a behavior. It does not prove production, nor that tests currently pass, unless you run them.

If you run tests, record the command and result. If you do not run them, say so.

## Assess

```text
What is actually tested?
What is not tested?
Which critical flows have tests?
Which critical flows have no tests?
Are tests executable from the repo as it stands?
Are tests stale vs current APIs?
Do tests contradict README claims? (likely CONFLICT)
```

Do not claim “good coverage” because a framework or coverage config exists. Coverage numbers in the repo may be `STALE`.

## Mocks and fixtures

Note what is mocked away (HTTP, clock, filesystem). Heavy mocking of the persistence layer means persistence behavior is `UNKNOWN` from tests.

## Untested critical paths

Call out auth, payments, migrations, webhooks, and deletion flows with no tests when those flows exist in source.
