\set ON_ERROR_STOP on
DROP EXTENSION IF EXISTS huanghoudiao;
CREATE EXTENSION huanghoudiao;

-- 1. Metadata & IMMUTABLE + PARALLEL SAFE audit
SELECT hhd_version() AS version;
SELECT hhd_info() ->> 'zh_name' AS zh_name, jsonb_array_length(hhd_info() -> 'modules') AS module_count;

SELECT
    count(*) AS total_funcs,
    count(*) FILTER (WHERE provolatile = 'i' AND proparallel = 's') AS immutable_parallel_safe
FROM pg_proc p
JOIN pg_depend d ON d.objid = p.oid
JOIN pg_extension e ON e.oid = d.refobjid
WHERE e.extname = 'huanghoudiao' AND d.deptype = 'e';

-- 2. Signed Hierarchy Validation, Roll-up & Explain (P&L with ratio nodes + memo node)
WITH pnl(nodes, leaves) AS (
    VALUES (
        '[
            {"id":"op_inc","parent":null,"op":"+","label":"營業利益"},
            {"id":"gp","parent":"op_inc","op":"+","label":"營業毛利"},
            {"id":"rev","parent":"gp","op":"+","label":"營業收入"},
            {"id":"rev_tw","parent":"rev","op":"+","label":"台灣營收"},
            {"id":"rev_jp","parent":"rev","op":"+","label":"日本營收"},
            {"id":"cogs","parent":"gp","op":"-","label":"營業成本"},
            {"id":"opex","parent":"op_inc","op":"-","label":"營業費用"},
            {"id":"headcount","parent":"op_inc","op":"~","label":"備忘人數"},
            {"id":"gm_pct","parent":"gp","op":"ratio","label":"毛利率","numerator":"gp","denominator":"rev"},
            {"id":"om_pct","parent":"op_inc","op":"ratio","label":"營益率","numerator":"op_inc","denominator":"rev"}
        ]'::jsonb,
        '{"rev_tw":8200000,"rev_jp":3800000,"cogs":7200000,"opex":2400000,"headcount":185}'::jsonb
    )
)
SELECT
    hhd_hierarchy_validate(nodes) ->> 'valid' AS valid_ok,
    (SELECT elem ->> 'value' FROM jsonb_array_elements(hhd_hierarchy_rollup(nodes, leaves)) elem WHERE elem ->> 'id' = 'rev') AS rev,
    (SELECT elem ->> 'value' FROM jsonb_array_elements(hhd_hierarchy_rollup(nodes, leaves)) elem WHERE elem ->> 'id' = 'gp') AS gp,
    (SELECT elem ->> 'value' FROM jsonb_array_elements(hhd_hierarchy_rollup(nodes, leaves)) elem WHERE elem ->> 'id' = 'op_inc') AS op_inc,
    (SELECT elem ->> 'ratio_pct' FROM jsonb_array_elements(hhd_hierarchy_rollup(nodes, leaves)) elem WHERE elem ->> 'id' = 'gm_pct') AS gm_pct,
    (SELECT elem ->> 'ratio_pct' FROM jsonb_array_elements(hhd_hierarchy_rollup(nodes, leaves)) elem WHERE elem ->> 'id' = 'om_pct') AS om_pct,
    hhd_hierarchy_explain(nodes, leaves, 'op_inc') ->> 'formula' AS op_inc_formula
FROM pnl;

-- Cycle rejection test
SELECT
    hhd_hierarchy_validate('[{"id":"a","parent":"b"},{"id":"b","parent":"a"}]'::jsonb) ->> 'valid' AS cycle_valid;

-- 3. Hamilton exact conservation allocation
SELECT
    hhd_allocate(100.0, ARRAY[1.0, 1.0, 1.0], 2) AS split_100,
    (SELECT sum(x) FROM unnest(hhd_allocate(100.0, ARRAY[1.0, 1.0, 1.0], 2)) x) AS split_sum;

-- 4. Step-down waterfall allocation
SELECT
    hhd_allocate_waterfall(
        '[
            {"from":"HQ","targets":[{"to":"TW","weight":60},{"to":"JP","weight":40}]},
            {"from":"TW","targets":[{"to":"BU_Cloud","weight":70},{"to":"BU_Retail","weight":30}]}
        ]'::jsonb,
        '{"HQ":1000000,"TW":200000,"JP":150000}'::jsonb,
        2
    ) AS waterfall_res;

-- 5. Reciprocal simultaneous-equation allocation (IT <-> HR <-> Admin)
SELECT
    hhd_allocate_reciprocal(
        '{"IT":120000,"HR":90000,"Admin":60000,"Sales":500000,"Factory":700000}'::jsonb,
        '{
            "IT":{"HR":0.15,"Admin":0.05,"Sales":0.45,"Factory":0.35},
            "HR":{"IT":0.10,"Admin":0.10,"Sales":0.30,"Factory":0.50},
            "Admin":{"IT":0.10,"HR":0.10,"Sales":0.40,"Factory":0.40}
        }'::jsonb,
        2
    ) AS reciprocal_res;

-- 6. Variance PVM, FX, and 4-factor telescoping Bridge
SELECT hhd_variance_pvm(1000, 50, 1150, 53) AS pvm_res;
SELECT hhd_variance_fx(100000, 31.2, 112000, 32.4) AS fx_res;
SELECT
    (b ->> 'base_total')::numeric AS base_total,
    (b ->> 'volume_variance')::numeric AS vol_var,
    (b ->> 'mix_variance')::numeric AS mix_var,
    (b ->> 'price_variance')::numeric AS price_var,
    (b ->> 'fx_variance')::numeric AS fx_var,
    (b ->> 'actual_total')::numeric AS actual_total,
    (b ->> 'residual')::numeric AS residual
FROM (
    SELECT hhd_variance_bridge('[
        {"item":"Server-Pro","base_qty":100,"base_price":1200,"base_rate":31.5,"actual_qty":130,"actual_price":1250,"actual_rate":32.2},
        {"item":"Edge-Lite","base_qty":300,"base_price":300,"base_rate":31.5,"actual_qty":270,"actual_price":290,"actual_rate":32.2}
    ]'::jsonb) AS b
) t;

-- 7. Top-down spreading with Hold/Lock
SELECT
    hhd_spread_topdown(12000000, ARRAY[20,25,25,30], ARRAY[true,false,false,false], ARRAY[2800000,0,0,0], 2) AS spread_q,
    (SELECT sum(x) FROM unnest(hhd_spread_topdown(12000000, ARRAY[20,25,25,30], ARRAY[true,false,false,false], ARRAY[2800000,0,0,0], 2)) x) AS spread_sum;

-- 8. What-If sensitivity grid
SELECT jsonb_array_length(
    hhd_whatif_sensitivity(
        '{"revenue":12000000,"variable_cost_ratio":0.60,"fixed_cost":2400000,"fx_rate":1.0}'::jsonb,
        '{"volume_pct":[-0.1,0,0.1],"price_pct":[-0.05,0,0.05],"fx_pct":[-0.03,0,0.03]}'::jsonb
    )
) AS scenario_count;

-- 9. Fiscal period roll-up (FY starting April)
SELECT
    elem ->> 'period' AS period,
    elem ->> 'fiscal_year' AS fy,
    elem ->> 'fiscal_quarter' AS fq,
    elem ->> 'ytd' AS ytd,
    elem ->> 'qtd' AS qtd,
    elem ->> 'mom_pct' AS mom_pct
FROM jsonb_array_elements(
    hhd_period_rollup(
        ARRAY['2025-04','2025-05','2025-06','2025-07'],
        ARRAY[1000,1100,1210,1300],
        4
    )
) elem;

-- 10. Parallel Query benchmark on 50,000 rows
CREATE TEMP TABLE bench_alloc AS
SELECT g AS id, (10000 + (g % 5000))::float8 AS total,
       ARRAY[1.0 + (g % 5), 2.0 + (g % 3), 3.0 + (g % 7), 4.0]::float8[] AS weights
FROM generate_series(1, 50000) g;

SET max_parallel_workers_per_gather = 4;
SET parallel_setup_cost = 0;
SET parallel_tuple_cost = 0;
EXPLAIN (ANALYZE, COSTS OFF)
SELECT count(*), round(sum((hhd_allocate(total, weights, 2))[1])::numeric, 2)
FROM bench_alloc;
