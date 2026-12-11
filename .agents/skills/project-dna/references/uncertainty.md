# Uncertainty, contradictions, and anti-hallucination

Load this file when recording unknowns, conflicts, or when tempted to guess.

## Absolute rule

Never fill missing project facts using:

- Generic programming conventions
- Framework defaults the repo does not configure
- Filenames or folder names
- Package names without usage
- README claims that contradict code
- What the app “probably” does
- How similar projects are built
- The agent’s prior experience
- Comments that contradict code
- TODO text alone

If evidence does not exist:

```text
UNKNOWN — repository evidence is insufficient.
```

If evidence conflicts:

```text
CONFLICT — [describe both pieces of evidence].
```

If something appears unfinished:

```text
STATUS: SUSPECTED INCOMPLETE
EVIDENCE: [specific evidence]
```

Never convert uncertainty into certainty.

## Unknowns register (mandatory)

Every DNA document includes this register, even if the list is short.

```text
UNKNOWN #001
Question:
Evidence inspected:
Current understanding:
Confidence:
What would resolve it:
```

Examples of valid unknowns: production hostname, why two task writers exist, whether `analytics.py` is loaded dynamically, whether tests pass, whether the Dockerfile is used.

## Contradictions register

When sources disagree, do not pick silently.

```text
CONFLICT #001
Topic:
Source A:
Source B:
Observed implementation:
Likely current truth (only if runtime path is evidenced):
Confidence:
Required verification:
```

Typical patterns:

- README says Firebase; code uses a local file store
- `.env.example` points at API X; deploy config points at Y
- Comment says deprecated; module is imported from `main`
- Feature described as complete; handler is a stub
- Tests assert behavior the UI copy contradicts

## Hierarchy reminder

Default rank: implementation → config/schemas/tests/infra → git history → documentation → comments → assumptions.

Exceptions are contextual (migrations vs current models). See `evidence-model.md`.

## DNA.md must not

- Invent users, APIs, schema relationships, or security guarantees
- Claim features work or are broken without evidence
- Delete uncertainty
- Assume unused-looking code is dead
- Assume dependencies are used
- Assume documentation is current
- Invent git hashes, dates, or coverage percentages
