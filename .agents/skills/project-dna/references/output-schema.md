# DNA.md output schema

Load this file together with `templates/DNA.template.md` when generating or updating `DNA.md`.

Default path: repository root `DNA.md`, unless the user specifies another location.

## Rules

- Follow sections **1–58** in order.
- If a section does not apply, write `N/A — [concrete reason]`. Do not omit the heading.
- Every meaningful statement must be specific to **this** repository.
- Cite paths and symbols for non-obvious claims.
- Include the Unknowns Register even if small.
- Include the Contradictions Register; if none found, say so and what was compared.
- Fill DNA metadata without inventing git hashes or timestamps. Use `UNKNOWN` when needed.
- Do not copy secret values.

## Required sections

1. **Project Identity** — name, repo identity, what it is in one factual paragraph
2. **Executive Reconstruction** — dense actual-state summary for another agent
3. **What This Project Actually Is** — implementation-backed description
4. **What It Is Not** — claims disproved or unsupported (README myths belong here + contradictions register)
5. **Product Purpose** — evidenced purpose; `UNKNOWN` if the repo does not say
6. **Users & Actors** — roles that exist in code (admin, anonymous, worker), not personas you invented
7. **Core Capabilities** — behaviors that have an implementation path
8. **Current Project State** — overall + per major area using `project-state.md`
9. **Feature Matrix** — evidence table
10. **Technology Stack** — for each important technology: version, role, where used, how used, why it matters, config, constraints — not a bullet list of names
11. **Repository Anatomy** — semantic map of directories and packages
12. **Architecture** — runtime architecture that exists
13. **Runtime Model** — processes, startup, request lifecycle
14. **Entry Points** — complete list
15. **Module / Domain Map**
16. **Dependency Graph** — internal + important external, by role
17. **Data Model**
18. **Data Flow** — real workflows only
19. **State Management**
20. **Authentication**
21. **Authorization**
22. **API Surface**
23. **External Services**
24. **Configuration & Environment** — names, purpose, required/optional; never values of secrets
25. **Database & Persistence**
26. **File & Asset Handling**
27. **Background Jobs & Async Systems**
28. **Events & Webhooks**
29. **UI / UX Architecture**
30. **Error & Failure Model**
31. **Validation**
32. **Testing**
33. **Build System**
34. **Development Workflow** — evidenced commands
35. **Deployment**
36. **Infrastructure**
37. **Observability**
38. **Performance** — MEASURED / OBSERVED / SUSPECTED / UNKNOWN
39. **Security** — observations, not an audit certificate
40. **Git / Historical Context**
41. **Legacy & Dead Code** — required vocabulary
42. **TODO / FIXME / HACK Inventory**
43. **Technical Debt**
44. **Known Limitations**
45. **Project Invariants**
46. **Source-of-Truth Map** — only real relationships
47. **Change Impact Map**
48. **"If You Change This" Map** — mandatory for major systems that exist
49. **Domain Glossary**
50. **Current Work Completed** — evidenced
51. **Remaining Work** — evidenced (TODOs, stubs, missing wiring)
52. **Known Bugs** — evidenced (failing tests, comments, obvious broken paths)
53. **Suspected Bugs** — labeled as suspected
54. **Unknowns Register** — mandatory
55. **Contradictions Register** — mandatory
56. **Agent Safety Boundaries**
57. **Reconstruction Confidence** — justified
58. **Final DNA Summary** — what another agent must remember

Then **DNA Metadata**:

```text
DNA Generated:          [timestamp if known, else UNKNOWN]
Repository Revision:    [git hash or UNKNOWN]
Repository Branch:      [branch or UNKNOWN]
Files Investigated:     [count or UNKNOWN]
Source Files Investigated:
Configuration Files Investigated:
Test Files Investigated:
Major Unknowns:         [count]
Major Contradictions:   [count]
DNA Revision:           [increment on updates; 1.0 on first create]
```

## Quality bar

The document must be factual, structured, searchable, internally consistent, explicit about uncertainty, and useful to another AI and a human maintainer.

Forbidden: marketing language, generic programming lectures, fake certainty, “this project uses a database” without naming it.

## Final DNA test

Imagine a new agent receives only this repository plus `DNA.md`. It should be able to locate architecture, flows, invariants, landmines, unknowns, and remaining work without rediscovering the tree from zero. If not, the extraction is incomplete.
