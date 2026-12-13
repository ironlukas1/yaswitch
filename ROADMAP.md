# yaswitch Execution Roadmap

Last updated: 2026-08-02
Owner: @ironlukas1

## Planning model

- **Wave** = major outcome window (what must be true at the end)
- **Tier** = priority lane inside a wave
  - **Tier 1** = blocking / must ship
  - **Tier 2** = high value / should ship
  - **Tier 3** = optional / stretch
- **Task** = concrete, testable unit of work

## Fixed product decisions

Scope narrowed on 2026-08-02: yaswitch targets **Sway on CachyOS** and a fixed
app set, rather than a general Wayland theming tool.

1. Primary persona: power user (you), with beginner-friendly path later.
2. Platform: **Sway / swayfx only**, on Arch-family Linux. Other compositors are
   out of scope, not deferred.
3. Priority order: **Speed → Safety/Stability → Compatibility/Flexibility**.
4. Supported apps are a **compiled-in registry**: kitty, waybar, rofi, sway,
   btop, gtk-3, gtk-4. Adding an app is a code change, not a config change.
5. A theme is **palette + wallpaper only**. Themes never name targets; every
   theme applies to every detected app.
6. yaswitch **owns whole files**. `bootstrap` edits each app's own config once,
   inside a marker block; applies only rewrite `yaswitch.*` payload files.
7. Apps that are not installed are **safe-skipped**, never errors.
8. Theme cycle is crucial, including shortcut flow.
9. JSON output should exist for debugging.
10. GUI-first future is desired (Qt6 / skwd-shell-style direction), not MVP.
11. **`--root <dir>` rebases every path onto a sandbox home** — this is the
    supported way to test changes without risking real configs. (Supersedes the
    earlier decision to allow default paths only.)
12. Planner owns global validation and app detection; the registry owns
    per-app paths, templates and reload behaviour.
13. Replayable dry-run traces are in scope; `--dry-run --diff` shows the exact
    change set.
14. Machine-readable error taxonomy docs are not required now.
15. Environment fingerprinting in debug mode is in scope.
16. New features must pass safety criteria first; speed optimization follows.
17. Canonical value proposition: **"one palette, applied to every app on the
    desktop, safely and in one keystroke."**

## Wave 1 — Core reliability and fast apply/cycle (current focus)

### Tier 1 (must ship)
- [ ] **W1-T1-01: Apply transaction hardening**
  - Define exact rollback boundary (what is always restorable, what is best-effort).
  - Enforce atomic journal semantics across all app adapters in apply path.
  - Add failure-injection tests for partial adapter failures.
  - **Acceptance**: no config-loss regression in tests; deterministic rollback result codes.

- [ ] **W1-T1-02: Cycle performance baseline**
  - Benchmark cycle on Sway + the registry app set (kitty/waybar/rofi/sway/btop/gtk).
  - Set concrete budget (target under 350ms dry-run, under 900ms apply on baseline machine).
  - Profile and optimize hottest code paths (planner/template/adapter dispatch).
  - **Acceptance**: benchmark report committed; thresholds enforced in CI/nightly.

- [ ] **W1-T1-03: Preflight policy implementation (chosen)**
  - Use strict preflight for destructive or non-recoverable operations.
  - Use warning-level preflight for recoverable adapter hiccups.
  - Add interactive confirmation only when operation risk is elevated.
  - **Acceptance**: clear reason-code mapping and prompt behavior tested.

- [ ] **W1-T1-04: Shortcut-first cycle UX**
  - Ensure shortcut installer and cycle command stay on same apply core path.
  - Validate Sway include generation + idempotent installer behavior.
  - **Acceptance**: shortcut integration tests pass; docs examples match output.

### Tier 2 (should ship)
- [ ] **W1-T2-01: Human-first CLI output polish**
  - Human-readable default output; pretty JSON with stable keys in `--json` mode.
  - Add single `-v` verbosity flag for deeper diagnostics.

- [ ] **W1-T2-02: Registry app reliability pass**
  - Verify each registry app renders and reloads correctly in the nested-sway sandbox.
  - GTK is the known-weak entry: an `@import` appended to a full third-party
    `gtk.css` can be overridden or never reached. Decide whether to keep it
    best-effort or generate a real GTK theme.

- [ ] **W1-T2-03: Debug evidence pack (chosen)**
  - `--debug` mode writes structured bundle: command args, env fingerprint, plan, apply report, adapter outcomes, rollback trace.
  - Redact private paths/tokens.
  - **Acceptance**: fingerprint fields are anonymized and stable for issue triage.

### Tier 3 (stretch)
- [ ] **W1-T3-01: Quick docs split refinement** (user docs vs contributor docs)
- [ ] **W1-T3-02: Troubleshooting templates for common failures**

---

## Wave 2 — Adapter scale-out and compatibility expansion

### Tier 1 (must ship)
- [ ] **W2-T1-01: Registry app expansion**
  - Candidates in rough order: fish, nvim, mpv, fastfetch, spicetify, VSCode.
  - Each needs a template, a bootstrap hook, and a reload story before landing.
  - **Acceptance**: sandbox verification per app; docs table updated.

- [ ] **W2-T1-02: Registry conformance suite**
  - Introduce a developer-only verification harness per registry app.
  - CI route for adapter authors; users are not required to run full conformance locally.
  - **Acceptance**: each app exposes a pass/fail conformance report; CI blocks merges when required checks fail.

- [ ] **W2-T1-03: Auto-detection robustness pass**
  - Improve app detection beyond "config directory exists".
  - Hard-fail only for critical unsupported states; soft-skip recoverable app-level reload failures.
  - **Acceptance**: detection tests per app with explicit hard-fail vs soft-skip assertions.

### Tier 2 (should ship)
- [ ] **W2-T2-01: Distribution packaging start** (AUR first, GitHub release artifacts next)
- [ ] **W2-T2-02: Versioning workflow** (alpha/beta milestones + release notes automation)
- [ ] **W2-T2-03: Docs consistency gates expansion**

### Tier 3 (stretch)
- [ ] **W2-T3-01: Initial plugin architecture skeleton for niche adapters**

---

## Wave 3 — GUI track + ecosystem readiness (post-v1 foundation)

### Tier 1 (must ship)
- [ ] **W3-T1-01: GUI architecture RFC**
  - Qt6-based shell direction, preserving CLI as source of truth.
  - **Acceptance**: approved RFC document with architecture diagram, IPC boundary, and parity requirements for `apply`/`cycle`.

- [ ] **W3-T1-02: Plugin model execution**
  - Compiled-in registry for main apps, plugin lane for niche targets.
  - **Acceptance**: plugin interface spec finalized and at least one proof-of-concept niche adapter loads via plugin path.

### Tier 2 (should ship)
- [ ] **W3-T2-01: Broader audience onboarding flow**
- [ ] **W3-T2-02: Optional telemetry for crash-only diagnostics (offline-first default)**

### Tier 3 (stretch)
- [ ] **W3-T3-01: Cross-machine sync concept validation**

---

## Chosen defaults for unresolved “you choose” answers

1. **Transactional scope**: planner + registry write operations are transactional; process-external runtime app state is best-effort.
2. **Sandbox strictness**: allow only yaswitch roots plus registry app config directories; reject path traversal and unknown write roots.
3. **Schema strictness**: unknown top-level keys fail, with a migration hint for the removed `targets` block.
4. **Cache policy**: content-hash cache for palette/wallpaper operations with explicit invalidation command.
5. **Critical failure policy**: hard-fail on write/rollback errors, soft-skip on isolated app reload failures.
6. **CI merge gates**: required on PR = `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace --all-features`.
7. **CI runtime budget**: target <= 12 minutes for required PR checks; heavier matrix/perf runs go nightly.
8. **Release risk policy**:
   - Alpha: tolerate non-critical bugs, block known safety/data-loss regressions.
   - Beta: block all known apply/rollback correctness issues; require clean required CI.
   - RC/stable: only critical fixes, no known regressions.
9. **Good-first-issue policy**: defer tagging until OSS onboarding starts (not now).
