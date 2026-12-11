<!-- antislop:start -->
## antislop
For UI, copy, people, mobile layout, code comments, or a pixel clone from a reference, read these installed skill files directly (use these paths even if a same-named global skill exists):
- Core filter, UI, copy, or code comments: `antislop`: `.agents/skills/antislop/SKILL.md`
- UI / visual: `antislop-ui`: `.agents/skills/antislop-ui/SKILL.md`
- Copy & text: `antislop-copywriting`: `.agents/skills/antislop-copywriting/SKILL.md`
- People: `antislop-human`: `.agents/skills/antislop-human/SKILL.md`
- Mobile / responsive: `antislop-layoutmobile`: `.agents/skills/antislop-layoutmobile/SKILL.md`
- Code comments: `antislop-code`: `.agents/skills/antislop-code/SKILL.md`
- Pixel clone or measured design spec: `antislop-pixel`: `.agents/skills/antislop-pixel/SKILL.md`
Before starting UI, web, copy, or code comment work, follow the core's "Two Usage Modes" section in strict order: explicit session instruction first, then global preference, then ask. A session instruction always wins. For a resolved mode, say `antislop active: <mode> (session override).` or `antislop active: <mode> (global preference).` once before presenting findings or making edits, using the actual mode and source. Acknowledging the user's request without naming the source does not replace this notice. For a task with no UI, copy, interface, or comment surface, do not load or apply antislop and do not ask the mode question.
Only an explicit choice of antislop during or after selects a session mode. A request to review, audit, or avoid file edits does not select a mode; read the global preference in that case. Another skill's mode does not select antislop's mode.
If the mode is unresolved, ask during/after and end the response; wait for the answer before any UI review, planning, or concept. For read-only tasks, put the active-mode notice only at the start of the final answer, never in progress messages. For editing tasks, announce before the first edit and omit it from the final answer.
To update antislop later: `npx antislop-ai --update`, or run `npx antislop-ai` and pick Overwrite them.
<!-- antislop:end -->

## Project UI Rules (`src/`)

Follow these component and interaction standards for all React/TypeScript screens in The Rice.

### 1. Tables (`src/components/DataTable.tsx`)
- Render all list/history/master/report tables with `<DataTable<T>>`; reserve hand-built `<table>` only for inline editable grids (e.g., `MillingOutputRowsEditor`) or print layouts.
- Supply a stable unique `rowKey` (database `id` or composite key), Thai `emptyText`, and `loading` state (renders `TableSkeleton` automatically).
- Define typed `ColumnDef<T>[]`:
  - Provide `sortValue` for numbers, dates, and computed values so sorting uses numeric comparison or Thai `localeCompare(..., "th")` accurately.
  - Provide `searchValue` whenever `render()` formats or combines nested fields not stored directly under `row[col.key]`.
  - Right-align (`align: "right"`) and add `className: "font-mono-num"` for all weights, quantities, prices, and currency totals.
- Place status, date-range, and entity filters in `filterSlot` rather than duplicating toolbar wrappers outside `<DataTable>`.

### 2. Autocomplete vs. Native `<select>`
- Use `<Autocomplete>` (`src/components/Autocomplete.tsx`) for all dynamic or master-data entity pickers: companies, products, warehouses, users, and roles.
  - Pass `options` as `{ value, label, sublabel?, keywords? }` (include code/phone/category in `sublabel`/`keywords` for fast search).
  - Always set `ariaLabel` (or `id` paired with `<label htmlFor>`).
  - Use `size="sm"` inside table `filterSlot` or compact inline rows; use default `size="md"` (`h-10`) in forms and modals.
  - Rely on its built-in `createPortal` (`z-[70]`, flip-aware) and capture-phase `Escape` handler so dropdowns never clip inside modals or close the parent `<Modal>` on `Esc`.
- Reserve native `<select>` strictly for small, closed enum sets (2–6 fixed options) where typing to search adds friction: page size (`10/25/50/100`), `transaction_type`, `price_unit`, `weight_deduct_mode`, `money_deduct_mode`, `payment_method`, `status` filter, `paper_size`, and `product.category`.

### 3. Modals, Dates, Feedback & Visual Tokens
- **Modals (`src/components/Modal.tsx`)**: Use `<Modal>` for all dialogs. Pass `onSubmit` guarded against double-submission (`if (!saving) ...`) so native `Enter` and `Ctrl/Cmd+Enter` submit safely while `Esc` closes.
- **Thai Dates (`src/components/ThaiDateInput.tsx`)**: Use `<ThaiDateInput>` for all user-facing date fields instead of raw `<input type="date">`.
- **Notifications & Confirmations (`src/lib/swal.ts`)**: Use `swal.toastSuccess`, `swal.toastError`, `swal.alertError`, `swal.confirm` (`danger: true` for destructive actions), and `swal.promptReason` (for void/edit reasons). Replace any `window.alert`/`confirm`/`prompt` with `swal`.
- **Design Tokens (`src/index.css`)**: Keep the warm stone + harvest amber palette (`stone-*`, primary `amber-700`/`amber-800`, danger `red-600`, `IBM Plex Sans Thai`, `.font-mono-num` for aligned numbers). Pair status colors with Thai text labels (never color-only status).

---

## Security & Backend Rules (`src-tauri/src/` & `src/lib/`)

### 1. Permission-Based RBAC (Backend Authority)
- Enforce authorization in Rust on every protected `#[tauri::command]` using `require_permission(conn, &session, "<key>")` or `require_any_permission(conn, &session, &[...])` from `src-tauri/src/security/rbac.rs`. Never rely on frontend checks alone.
- Keep `src/lib/permissions.ts` (`hasPermission`, `hasAnyPermission`, `canAccessTab`, `TAB_PERMISSION_MAP`) synchronized with `PERMISSIONS` in `src-tauri/src/security/rbac.rs` to gate tabs, buttons, and actions in the UI.
- When adding a new permission key: register it in `rbac.rs::PERMISSIONS`, update `TAB_PERMISSION_MAP` if it gates a tab, and add backend tests.
- Every role or user-override mutation MUST enforce:
  - `validate_permission_keys` / `validate_overrides`
  - `ensure_not_escalating` (non-super-admin cannot grant permissions they do not hold)
  - `count_active_super_admins` (never deactivate, delete, or demote the last active `super_admin`)

### 2. Authoritative Domain Math & Transactional Integrity
- Compute all persisted ticket financials exclusively in `src-tauri/src/domain/calculator.rs`. Whenever changing formulas, update `src/lib/calculator.ts` (live preview mirror) and Rust unit tests in the same change.
- Run all multi-step SQLite writes inside `db::with_transaction` (`TransactionBehavior::Immediate`), emit `write_audit_log` with `before_json`/`after_json` for sensitive mutations, and keep dual error logging (`error_logs` + `logs/error.log`) intact.
- Keep `src-tauri/src/db/migrations.rs` additive and non-destructive (`CREATE TABLE IF NOT EXISTS` + `PRAGMA table_info` guards) so older `.db` backups restore cleanly.

### 3. Input Validation, SQL & Filesystem Safety
- Use parameterized queries (`rusqlite::params!`) everywhere; never interpolate user input into SQL strings.
- Validate trimmed non-empty strings, allowed enum values, finite non-negative numbers, and valid state transitions (`pending_out` → `completed` → `voided`) in Rust before writing.
- Sanitize all export filenames with `Path::file_name()`, whitelist extensions (`.pdf`, `.xlsx`, `.csv`), and restrict file read/write/open operations to canonicalized paths inside `AppPaths` (`exports/`, `backups/`).

### 4. Authentication, Secrets & Destructive Operations
- Hash passwords only via `security/auth.rs::hash_password` (Argon2id with `OsRng` salt); never hardcode or seed default admin passwords (initial admin is created one-shot via `complete_initial_setup` only when 0 admins exist).
- Never expose sensitive settings (`mill_tax_id`, local filesystem paths) on unauthenticated commands; keep unauthenticated boot endpoints minimal.
- Before any destructive DB operation (`restore_backup`, `reset_system`), require explicit permission + admin password re-verification (for reset) + an automatic SQLite Online Backup safety snapshot (`therice_prerestore_*` / `therice_prereset_*`), and validate backup schema before overwriting the live DB.

### 5. Tauri CSP & Capabilities
- Keep `src-tauri/capabilities/default.json` least-privilege: grant only the exact window and plugin permissions used by the app.
- Keep `src-tauri/tauri.conf.json` CSP strict (`default-src 'self'`), preserving `blob:` and `data:` only for `img-src`, `font-src`, `frame-src`, and `object-src` (required by `pdfmake` previews and canvas stamps), without adding `'unsafe-eval'` or wildcard external origins.
