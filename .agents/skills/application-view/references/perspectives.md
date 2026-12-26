# Engineering & Functional Perspectives

Attach perspectives to the `application`, every module `component`, and (where relevant)
entities and storage/database elements using their `perspectives` prop:

```json
{ "name": "Layer", "value": "UI / Route", "color": "blue", "description": "..." }
```

## Standard Perspective Set (6–7 Perspectives)

| Perspective | Scope | Purpose | Badge `value` Examples | Color Mapping |
| --- | --- | --- | --- | --- |
| **Layer** | All modules, entities, storage | Horizontal architectural tier (user-facing → core/storage → side support) | `UI / Route`, `Shared UI`, `Feature Logic`, `Service`, `Data / Model`, `Storage`, `Utility / Adapter` | `blue` UI/Route, `green` Feature Logic, `yellow` Service/Orchestration, `grey` Data/Storage/Utility |
| **Domain** | All modules, entities, storage | Vertical functional/cross-cutting slice (what capability it supports) | `Navigation & Shell`, `Core Editing`, `Diagram Authoring`, `C4 / Modeling`, `Validation & IO`, `Export & Layout`, `AI / Automation`, `Persistence`, `Audit / Logging` | Consistent hue per vertical domain (`blue`, `green`, `yellow`, `red`, `grey`) |
| **Size & Complexity** | App & all modules | File count, LOC, max file size, and average branching complexity per file | `20 files · 4.1k LOC · cx 14` | `green` small/low complexity, `blue` moderate, `yellow` large/medium-high complexity, `red` hotspot (very large or high complexity) |
| **Velocity** | App & all modules | Git commit churn (`commits` touching the module & `%` of repo history) | `84 commits (16%)` | `grey` stable/low churn (< 5%), `blue` steady (5–15%), `yellow` active (15–30%), `red` hotspot (> 30%) |
| **Tests** | App & all modules | Test file count, test case count (`it`/`test`), and test density | `14 specs · 142 tests` | `green` well-covered (high tests/kLOC), `blue` moderate coverage, `yellow` light coverage, `red` untested / gap |
| **Security** *(when applicable)* | Modules with security/trust relevance | Trust boundaries, input validation, authn/authz, XSS/injection/sanitization, storage isolation, external tool surfaces | `Input Validation`, `Trust Boundary`, `Sanitization`, `Local Sandbox`, `AuthN / AuthZ`, `External API` | `red` external/untrusted entry point or auth boundary, `yellow` validation/sanitization/storage boundary, `green` pure/isolated logic, `grey` low surface |

### Guidelines

- **Functional clarity first:** Every module's `description` on the diagram states *what user or
  engineering function it performs* (not just folder names), while `Layer` and `Domain`
  perspectives let reviewers switch between horizontal layers and vertical capabilities.
- **Include Security whenever the app has any trust boundary:** Web apps with file/XML/JSON
  import, HTML/SVG/XML export, browser storage, MCP or API endpoints, or authn/authz all have
  a meaningful Security perspective. Omit `Security` only for purely offline toy utilities with
  no external inputs, persistence, or trust boundaries.
- **Thresholds are relative to the codebase:** Calibrate `Size & Complexity`, `Velocity`, and
  `Tests` colors to the repository's distribution (quartiles or clear thresholds) and explain
  the exact numbers (file count, LOC, avg/max file size, complexity score, commit count, spec
  count, test count) in each perspective's `description`.
- **Keep values compact:** Perspective badge `value` strings render inside a small pill on the
  element corner—keep them short (≤ 24 chars, e.g. `18 files · 3.8k LOC`, `62 commits (12%)`,
  `11 specs · 98 tests`), and put full breakdowns in `description`.
