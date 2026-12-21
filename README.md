# 黃喉貂 `huanghoudiao`

<p align="center"><img src="assets/huanghoudiao-logo.jpg" width="200" alt="huanghoudiao logo" /></p>

![黃喉貂 huanghoudiao](assets/huanghoudiao-hero.jpg)

Pure-Rust PostgreSQL 19 EPM planning, signed hierarchy roll-up, driver and reciprocal cost allocation, and PVM/FX variance bridge extension — plus a standalone zero-dependency CLI.

Part of the **Taiwan Wildlife PostgreSQL Extension Family** (#18). Designed around functional pure-computation in PostgreSQL memory using native PostgreSQL standard types (`double precision[]`, `text[]`, `boolean[]`, `jsonb`), with zero vanity custom data types and zero external runtime dependencies.

## Architecture

- `crates/huanghoudiao-core`: Pure-Rust EPM calculation kernel (zero `unsafe`, 100% deterministic).
- `crates/huanghoudiao-pg`: PostgreSQL 19 `pgrx` extension (`huanghoudiao.so`, 3.9 MiB) exposing 14 `IMMUTABLE` + `PARALLEL SAFE` SQL functions.
- `crates/huanghoudiao-cli`: Standalone single-file CLI (`huanghoudiao`, 1.4 MiB) sharing the exact same Rust core.

## Functions (14/14 `IMMUTABLE` + `PARALLEL SAFE`)

### 1. Signed Hierarchy Roll-up
- `hhd_hierarchy_validate(nodes jsonb) -> jsonb` — Checks duplicate IDs, missing parents, invalid operators (`+`, `-`, `~`, `ratio`), missing ratio operands, and cycles.
- `hhd_hierarchy_rollup(nodes jsonb, leaf_values jsonb) -> jsonb` — Bottom-up signed roll-up supporting `+`, `-`, `~` (memo / excluded), and `ratio` nodes recomputed from rolled-up numerator/denominator at every level.
- `hhd_hierarchy_explain(nodes jsonb, leaf_values jsonb, target_id text) -> jsonb` — Full audit trail showing exact child contributions and formula for any node.

### 2. Cost Allocation & Reciprocal Solving
- `hhd_allocate(total float8, weights float8[], decimals int4 DEFAULT 2) -> float8[]` — Largest Remainder (Hamilton) allocation with strict exact conservation (zero rounding drift).
- `hhd_allocate_waterfall(rules jsonb, pools jsonb, decimals int4 DEFAULT 2) -> jsonb` — Multi-step waterfall (step-down) allocation with full step logs and conservation verification.
- `hhd_allocate_reciprocal(direct_costs jsonb, service_matrix jsonb, decimals int4 DEFAULT 2) -> jsonb` — Closed-form simultaneous linear equation solver `(I - P^T)x = b` via Gaussian elimination with partial pivoting for mutually-serving support departments (e.g., IT, HR, Admin).

### 3. Variance & Waterfall Bridge
- `hhd_variance_pvm(base_qty, base_price, actual_qty, actual_price) -> jsonb` — Exact Price-Volume-Interaction decomposition (`residual = 0`).
- `hhd_variance_fx(base_local, base_rate, actual_local, actual_rate) -> jsonb` — Exact Constant-Currency vs FX impact decomposition (`residual = 0`).
- `hhd_variance_bridge(items jsonb) -> jsonb` — Exact 4-factor telescoping Portfolio Variance Bridge (`Volume + Mix + Price + FX`, `residual = 0`) with `waterfall_steps` ready for direct chart rendering (e.g. with `baseniao`).

### 4. Planning, What-If & Fiscal Periods
- `hhd_spread_topdown(target_total, baseline_weights, locked_mask, locked_values, decimals DEFAULT 2) -> float8[]` — Top-down budget spreading with Hold/Lock slots and exact conservation.
- `hhd_whatif_sensitivity(base jsonb, drivers jsonb) -> jsonb` — Multi-driver Cartesian sensitivity grid (volume, price, FX, variable cost ratio).
- `hhd_period_rollup(periods text[], values float8[], fy_start_month int4 DEFAULT 1) -> jsonb` — Fiscal calendar YTD, QTD, MAT (rolling 12-month), MoM, and YoY metrics.

### 5. Metadata
- `hhd_version() -> text`
- `hhd_info() -> jsonb`

## Live PostgreSQL 19.0 Verification

- 14/14 functions verified `provolatile = 'i'` (`IMMUTABLE`) and `proparallel = 's'` (`PARALLEL SAFE`).
- 50,000-row Hamilton allocation benchmark on PG 19.0: `15.702 ms` (4 parallel workers) vs `27.770 ms` (serial).
- Full SQL verification script: `tests/pg19_verify.sql`.


## Cross-Animal Pipeline: `huanghoudiao` × `baseniao` (100% In-DB PNGs)

Because `huanghoudiao` speaks native PostgreSQL standard types (`double precision[]`, `text[]`, `jsonb`), its variance bridge and What-If sensitivity outputs pipe directly into `baseniao` (`baseniao_bar_svg`, `baseniao_heatmap_svg`, `baseniao_svg_to_png`) inside a single SQL CTE without Python or external BI servers:

![Variance Bridge rendered in PG 19.0](assets/hhd-baseniao-variance-bridge.png)

![What-If Sensitivity Heatmap rendered in PG 19.0](assets/hhd-baseniao-whatif-heatmap.png)

## License

Apache-2.0. See `LICENSE` and `THIRD_PARTY_NOTICES.md`.
