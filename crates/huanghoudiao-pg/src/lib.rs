use huanghoudiao_core::{
    allocation::{allocate_hamilton, allocate_reciprocal, allocate_waterfall, WaterfallRule},
    hierarchy::{explain_node, rollup_hierarchy, validate_hierarchy, HierarchyNode},
    planning::{period_rollup, spread_topdown, whatif_sensitivity, WhatIfBase, WhatIfDrivers},
    variance::{variance_bridge, variance_fx, variance_pvm, BridgeItemInput},
};
use pgrx::prelude::*;
use pgrx::JsonB;
use std::collections::BTreeMap;

::pgrx::pg_module_magic!();

#[pg_extern(immutable, parallel_safe)]
fn hhd_version() -> &'static str {
    huanghoudiao_core::version()
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_info() -> JsonB {
    JsonB(serde_json::to_value(huanghoudiao_core::info()).expect("serialize info"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_hierarchy_validate(nodes: JsonB) -> JsonB {
    let parsed: Vec<HierarchyNode> = serde_json::from_value(nodes.0)
        .unwrap_or_else(|e| error!("hhd_hierarchy_validate: invalid nodes JSON: {}", e));
    let res = validate_hierarchy(&parsed);
    JsonB(serde_json::to_value(res).expect("serialize validation"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_hierarchy_rollup(nodes: JsonB, leaf_values: JsonB) -> JsonB {
    let parsed_nodes: Vec<HierarchyNode> = serde_json::from_value(nodes.0)
        .unwrap_or_else(|e| error!("hhd_hierarchy_rollup: invalid nodes JSON: {}", e));
    let parsed_leaves: BTreeMap<String, f64> = serde_json::from_value(leaf_values.0)
        .unwrap_or_else(|e| error!("hhd_hierarchy_rollup: invalid leaf_values JSON: {}", e));
    let rows = rollup_hierarchy(&parsed_nodes, &parsed_leaves)
        .unwrap_or_else(|e| error!("hhd_hierarchy_rollup: {}", e));
    JsonB(serde_json::to_value(rows).expect("serialize rollup"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_hierarchy_explain(nodes: JsonB, leaf_values: JsonB, target_id: &str) -> JsonB {
    let parsed_nodes: Vec<HierarchyNode> = serde_json::from_value(nodes.0)
        .unwrap_or_else(|e| error!("hhd_hierarchy_explain: invalid nodes JSON: {}", e));
    let parsed_leaves: BTreeMap<String, f64> = serde_json::from_value(leaf_values.0)
        .unwrap_or_else(|e| error!("hhd_hierarchy_explain: invalid leaf_values JSON: {}", e));
    let exp = explain_node(&parsed_nodes, &parsed_leaves, target_id)
        .unwrap_or_else(|e| error!("hhd_hierarchy_explain: {}", e));
    JsonB(serde_json::to_value(exp).expect("serialize explain"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_allocate(total: f64, weights: Vec<f64>, decimals: default!(i32, 2)) -> Vec<f64> {
    allocate_hamilton(total, &weights, decimals)
        .unwrap_or_else(|e| error!("hhd_allocate: {}", e))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_allocate_waterfall(rules: JsonB, pools: JsonB, decimals: default!(i32, 2)) -> JsonB {
    let parsed_rules: Vec<WaterfallRule> = serde_json::from_value(rules.0)
        .unwrap_or_else(|e| error!("hhd_allocate_waterfall: invalid rules JSON: {}", e));
    let parsed_pools: BTreeMap<String, f64> = serde_json::from_value(pools.0)
        .unwrap_or_else(|e| error!("hhd_allocate_waterfall: invalid pools JSON: {}", e));
    let res = allocate_waterfall(&parsed_rules, &parsed_pools, decimals)
        .unwrap_or_else(|e| error!("hhd_allocate_waterfall: {}", e));
    JsonB(serde_json::to_value(res).expect("serialize waterfall"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_allocate_reciprocal(
    direct_costs: JsonB,
    service_matrix: JsonB,
    decimals: default!(i32, 2),
) -> JsonB {
    let parsed_costs: BTreeMap<String, f64> = serde_json::from_value(direct_costs.0)
        .unwrap_or_else(|e| error!("hhd_allocate_reciprocal: invalid direct_costs JSON: {}", e));
    let parsed_matrix: BTreeMap<String, BTreeMap<String, f64>> =
        serde_json::from_value(service_matrix.0).unwrap_or_else(|e| {
            error!("hhd_allocate_reciprocal: invalid service_matrix JSON: {}", e)
        });
    let res = allocate_reciprocal(&parsed_costs, &parsed_matrix, decimals)
        .unwrap_or_else(|e| error!("hhd_allocate_reciprocal: {}", e));
    JsonB(serde_json::to_value(res).expect("serialize reciprocal"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_variance_pvm(
    base_qty: f64,
    base_price: f64,
    actual_qty: f64,
    actual_price: f64,
) -> JsonB {
    let res = variance_pvm(base_qty, base_price, actual_qty, actual_price);
    JsonB(serde_json::to_value(res).expect("serialize pvm"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_variance_fx(
    base_local: f64,
    base_rate: f64,
    actual_local: f64,
    actual_rate: f64,
) -> JsonB {
    let res = variance_fx(base_local, base_rate, actual_local, actual_rate);
    JsonB(serde_json::to_value(res).expect("serialize fx"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_variance_bridge(items: JsonB) -> JsonB {
    let parsed_items: Vec<BridgeItemInput> = serde_json::from_value(items.0)
        .unwrap_or_else(|e| error!("hhd_variance_bridge: invalid items JSON: {}", e));
    let res = variance_bridge(&parsed_items)
        .unwrap_or_else(|e| error!("hhd_variance_bridge: {}", e));
    JsonB(serde_json::to_value(res).expect("serialize bridge"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_spread_topdown(
    target_total: f64,
    baseline_weights: Vec<f64>,
    locked_mask: Vec<bool>,
    locked_values: Vec<f64>,
    decimals: default!(i32, 2),
) -> Vec<f64> {
    spread_topdown(
        target_total,
        &baseline_weights,
        &locked_mask,
        &locked_values,
        decimals,
    )
    .unwrap_or_else(|e| error!("hhd_spread_topdown: {}", e))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_whatif_sensitivity(base: JsonB, drivers: JsonB) -> JsonB {
    let parsed_base: WhatIfBase = serde_json::from_value(base.0)
        .unwrap_or_else(|e| error!("hhd_whatif_sensitivity: invalid base JSON: {}", e));
    let parsed_drivers: WhatIfDrivers = serde_json::from_value(drivers.0)
        .unwrap_or_else(|e| error!("hhd_whatif_sensitivity: invalid drivers JSON: {}", e));
    let res = whatif_sensitivity(&parsed_base, &parsed_drivers)
        .unwrap_or_else(|e| error!("hhd_whatif_sensitivity: {}", e));
    JsonB(serde_json::to_value(res).expect("serialize whatif"))
}

#[pg_extern(immutable, parallel_safe)]
fn hhd_period_rollup(
    periods: Vec<String>,
    values: Vec<f64>,
    fy_start_month: default!(i32, 1),
) -> JsonB {
    let res = period_rollup(&periods, &values, fy_start_month)
        .unwrap_or_else(|e| error!("hhd_period_rollup: {}", e));
    JsonB(serde_json::to_value(res).expect("serialize period_rollup"))
}
