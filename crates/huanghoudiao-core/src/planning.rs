use crate::allocation::allocate_hamilton;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Top-down budget spreading with Hold/Lock support and exact Hamilton conservation.
pub fn spread_topdown(
    target_total: f64,
    baseline_weights: &[f64],
    locked_mask: &[bool],
    locked_values: &[f64],
    decimals: i32,
) -> Result<Vec<f64>, String> {
    let n = baseline_weights.len();
    if n == 0 {
        return Err("baseline_weights cannot be empty".to_string());
    }
    if locked_mask.len() != n || locked_values.len() != n {
        return Err(
            "baseline_weights, locked_mask, and locked_values must have identical lengths"
                .to_string(),
        );
    }
    let dp = decimals.clamp(0, 6);
    let mut out = vec![0.0; n];
    let mut locked_sum = 0.0;
    let mut unlocked_indices = Vec::new();
    let mut unlocked_weights = Vec::new();

    for i in 0..n {
        if locked_mask[i] {
            let lv = crate::round_dp(locked_values[i], dp);
            out[i] = lv;
            locked_sum += lv;
        } else {
            unlocked_indices.push(i);
            unlocked_weights.push(baseline_weights[i]);
        }
    }

    let target_rounded = crate::round_dp(target_total, dp);
    let locked_sum = crate::round_dp(locked_sum, dp);

    if unlocked_indices.is_empty() {
        if (locked_sum - target_rounded).abs() > 1e-6 {
            return Err(format!(
                "all slots are locked with sum {} which does not match target_total {}",
                locked_sum, target_rounded
            ));
        }
        return Ok(out);
    }

    let remaining = crate::round_dp(target_rounded - locked_sum, dp);
    let distributed = allocate_hamilton(remaining, &unlocked_weights, dp)?;
    for (idx, val) in unlocked_indices.into_iter().zip(distributed.into_iter()) {
        out[idx] = val;
    }

    Ok(out)
}

fn default_one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhatIfBase {
    pub revenue: f64,
    pub variable_cost_ratio: f64,
    pub fixed_cost: f64,
    #[serde(default = "default_one")]
    pub fx_rate: f64,
}

fn default_zero_vec() -> Vec<f64> {
    vec![0.0]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhatIfDrivers {
    #[serde(default = "default_zero_vec")]
    pub volume_pct: Vec<f64>,
    #[serde(default = "default_zero_vec")]
    pub price_pct: Vec<f64>,
    #[serde(default = "default_zero_vec")]
    pub fx_pct: Vec<f64>,
    #[serde(default = "default_zero_vec")]
    pub variable_cost_ratio_delta: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhatIfScenarioRow {
    pub scenario_id: usize,
    pub volume_pct: f64,
    pub price_pct: f64,
    pub fx_pct: f64,
    pub variable_cost_ratio: f64,
    pub revenue: f64,
    pub gross_profit: f64,
    pub gross_margin_pct: f64,
    pub operating_income: f64,
    pub operating_margin_pct: f64,
    pub operating_income_delta: f64,
}

pub fn whatif_sensitivity(
    base: &WhatIfBase,
    drivers: &WhatIfDrivers,
) -> Result<Vec<WhatIfScenarioRow>, String> {
    let vols = if drivers.volume_pct.is_empty() {
        vec![0.0]
    } else {
        drivers.volume_pct.clone()
    };
    let prices = if drivers.price_pct.is_empty() {
        vec![0.0]
    } else {
        drivers.price_pct.clone()
    };
    let fxs = if drivers.fx_pct.is_empty() {
        vec![0.0]
    } else {
        drivers.fx_pct.clone()
    };
    let vcr_deltas = if drivers.variable_cost_ratio_delta.is_empty() {
        vec![0.0]
    } else {
        drivers.variable_cost_ratio_delta.clone()
    };

    let base_rev = base.revenue * base.fx_rate;
    let base_gp = base_rev * (1.0 - base.variable_cost_ratio);
    let base_opinc = base_gp - base.fixed_cost;

    let mut rows = Vec::new();
    let mut sid = 0usize;
    for &vp in &vols {
        for &pp in &prices {
            for &fp in &fxs {
                for &vd in &vcr_deltas {
                    sid += 1;
                    let vcr = (base.variable_cost_ratio + vd).clamp(0.0, 2.0);
                    let rev = base.revenue * (1.0 + vp) * (1.0 + pp) * base.fx_rate * (1.0 + fp);
                    // Variable cost scales with volume and fx, not pure price increase, unless vcr_delta shifts it
                    let var_cost = base.revenue
                        * (1.0 + vp)
                        * base.fx_rate
                        * (1.0 + fp)
                        * vcr;
                    let gp = rev - var_cost;
                    let opinc = gp - base.fixed_cost;
                    let gm_pct = if rev.abs() > 1e-12 {
                        (gp / rev) * 100.0
                    } else {
                        0.0
                    };
                    let om_pct = if rev.abs() > 1e-12 {
                        (opinc / rev) * 100.0
                    } else {
                        0.0
                    };
                    rows.push(WhatIfScenarioRow {
                        scenario_id: sid,
                        volume_pct: crate::round_dp(vp * 100.0, 4),
                        price_pct: crate::round_dp(pp * 100.0, 4),
                        fx_pct: crate::round_dp(fp * 100.0, 4),
                        variable_cost_ratio: crate::round_dp(vcr, 6),
                        revenue: crate::round_dp(rev, 4),
                        gross_profit: crate::round_dp(gp, 4),
                        gross_margin_pct: crate::round_dp(gm_pct, 4),
                        operating_income: crate::round_dp(opinc, 4),
                        operating_margin_pct: crate::round_dp(om_pct, 4),
                        operating_income_delta: crate::round_dp(opinc - base_opinc, 4),
                    });
                }
            }
        }
    }
    Ok(rows)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeriodRollupRow {
    pub period: String,
    pub fiscal_year: i32,
    pub fiscal_quarter: i32,
    pub fiscal_month: i32,
    pub value: f64,
    pub ytd: f64,
    pub qtd: f64,
    pub mat: Option<f64>,
    pub mom_diff: Option<f64>,
    pub mom_pct: Option<f64>,
    pub yoy_diff: Option<f64>,
    pub yoy_pct: Option<f64>,
}

fn parse_ym(s: &str) -> Result<(i32, i32), String> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 2 {
        return Err(format!("invalid period '{}', expected YYYY-MM", s));
    }
    let y: i32 = parts[0]
        .parse()
        .map_err(|_| format!("invalid year in '{}'", s))?;
    let m: i32 = parts[1]
        .parse()
        .map_err(|_| format!("invalid month in '{}'", s))?;
    if !(1..=12).contains(&m) {
        return Err(format!("month out of range in '{}'", s));
    }
    Ok((y, m))
}

/// Compute fiscal YTD, QTD, MAT (rolling 12m), MoM, and YoY for monthly time series.
pub fn period_rollup(
    periods: &[String],
    values: &[f64],
    fy_start_month: i32,
) -> Result<Vec<PeriodRollupRow>, String> {
    if periods.len() != values.len() {
        return Err("periods and values must have identical lengths".to_string());
    }
    if periods.is_empty() {
        return Err("periods cannot be empty".to_string());
    }
    if !(1..=12).contains(&fy_start_month) {
        return Err("fy_start_month must be between 1 and 12".to_string());
    }

    let mut entries: Vec<((i32, i32), String, f64)> = Vec::with_capacity(periods.len());
    for (p, &v) in periods.iter().zip(values.iter()) {
        let ym = parse_ym(p)?;
        entries.push((ym, p.clone(), v));
    }
    entries.sort_by_key(|e| e.0);

    let val_by_ym: BTreeMap<(i32, i32), f64> = entries.iter().map(|e| (e.0, e.2)).collect();

    let mut ytd_acc: BTreeMap<i32, f64> = BTreeMap::new();
    let mut qtd_acc: BTreeMap<(i32, i32), f64> = BTreeMap::new();
    let mut out = Vec::with_capacity(entries.len());

    for (idx, &((year, month), ref period, val)) in entries.iter().enumerate() {
        let fiscal_month = ((month - fy_start_month + 12) % 12) + 1;
        let fiscal_year = if fy_start_month == 1 {
            year
        } else if month >= fy_start_month {
            year + 1
        } else {
            year
        };
        let fiscal_quarter = ((fiscal_month - 1) / 3) + 1;

        let ytd_entry = ytd_acc.entry(fiscal_year).or_insert(0.0);
        *ytd_entry += val;
        let ytd = *ytd_entry;

        let qtd_entry = qtd_acc.entry((fiscal_year, fiscal_quarter)).or_insert(0.0);
        *qtd_entry += val;
        let qtd = *qtd_entry;

        // Rolling 12-month MAT (checks 12 consecutive calendar months if present)
        let mat = if idx >= 11 {
            let mut sum12 = 0.0;
            let mut all_present = true;
            let mut cy = year;
            let mut cm = month;
            for _ in 0..12 {
                if let Some(&v) = val_by_ym.get(&(cy, cm)) {
                    sum12 += v;
                } else {
                    all_present = false;
                    break;
                }
                cm -= 1;
                if cm == 0 {
                    cm = 12;
                    cy -= 1;
                }
            }
            if all_present {
                Some(crate::round_dp(sum12, 6))
            } else {
                None
            }
        } else {
            None
        };

        let (prev_y, prev_m) = if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        };
        let (mom_diff, mom_pct) = match val_by_ym.get(&(prev_y, prev_m)) {
            Some(&pv) => {
                let diff = val - pv;
                let pct = if pv.abs() > 1e-12 {
                    Some(crate::round_dp((diff / pv) * 100.0, 4))
                } else {
                    None
                };
                (Some(crate::round_dp(diff, 6)), pct)
            }
            None => (None, None),
        };

        let (yoy_diff, yoy_pct) = match val_by_ym.get(&(year - 1, month)) {
            Some(&pyv) => {
                let diff = val - pyv;
                let pct = if pyv.abs() > 1e-12 {
                    Some(crate::round_dp((diff / pyv) * 100.0, 4))
                } else {
                    None
                };
                (Some(crate::round_dp(diff, 6)), pct)
            }
            None => (None, None),
        };

        out.push(PeriodRollupRow {
            period: period.clone(),
            fiscal_year,
            fiscal_quarter,
            fiscal_month,
            value: crate::round_dp(val, 6),
            ytd: crate::round_dp(ytd, 6),
            qtd: crate::round_dp(qtd, 6),
            mat,
            mom_diff,
            mom_pct,
            yoy_diff,
            yoy_pct,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allocation::*;
    use crate::hierarchy::*;
    use crate::variance::*;

    #[test]
    fn test_hierarchy_signed_rollup_and_ratio() {
        let nodes = vec![
            HierarchyNode { id: "net_income".into(), parent: None, op: "+".into(), weight: 1.0, label: Some("淨利".into()), numerator: None, denominator: None },
            HierarchyNode { id: "gross_profit".into(), parent: Some("net_income".into()), op: "+".into(), weight: 1.0, label: Some("毛利".into()), numerator: None, denominator: None },
            HierarchyNode { id: "revenue".into(), parent: Some("gross_profit".into()), op: "+".into(), weight: 1.0, label: Some("營收".into()), numerator: None, denominator: None },
            HierarchyNode { id: "cogs".into(), parent: Some("gross_profit".into()), op: "-".into(), weight: 1.0, label: Some("銷貨成本".into()), numerator: None, denominator: None },
            HierarchyNode { id: "opex".into(), parent: Some("net_income".into()), op: "-".into(), weight: 1.0, label: Some("營業費用".into()), numerator: None, denominator: None },
            HierarchyNode { id: "memo_headcount".into(), parent: Some("net_income".into()), op: "~".into(), weight: 1.0, label: Some("備忘人數".into()), numerator: None, denominator: None },
            HierarchyNode { id: "gross_margin".into(), parent: Some("gross_profit".into()), op: "ratio".into(), weight: 1.0, label: Some("毛利率".into()), numerator: Some("gross_profit".into()), denominator: Some("revenue".into()) },
        ];
        let mut leaves = BTreeMap::new();
        leaves.insert("revenue".into(), 1000.0);
        leaves.insert("cogs".into(), 600.0);
        leaves.insert("opex".into(), 250.0);
        leaves.insert("memo_headcount".into(), 50.0);

        let rows = rollup_hierarchy(&nodes, &leaves).unwrap();
        let by_id: BTreeMap<_, _> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
        assert_eq!(by_id["gross_profit"].value, Some(400.0));
        assert_eq!(by_id["net_income"].value, Some(150.0));
        assert_eq!(by_id["gross_margin"].value, Some(0.4));
        assert_eq!(by_id["gross_margin"].ratio_pct, Some(40.0));

        let exp = explain_node(&nodes, &leaves, "gross_margin").unwrap();
        assert_eq!(exp.value, Some(0.4));
    }

    #[test]
    fn test_hierarchy_cycle_detection() {
        let nodes = vec![
            HierarchyNode { id: "a".into(), parent: Some("b".into()), op: "+".into(), weight: 1.0, label: None, numerator: None, denominator: None },
            HierarchyNode { id: "b".into(), parent: Some("a".into()), op: "+".into(), weight: 1.0, label: None, numerator: None, denominator: None },
        ];
        let v = validate_hierarchy(&nodes);
        assert!(!v.valid);
    }

    #[test]
    fn test_hamilton_exact_conservation() {
        let res = allocate_hamilton(100.0, &[1.0, 1.0, 1.0], 2).unwrap();
        assert_eq!(res, vec![33.34, 33.33, 33.33]);
        let sum: f64 = res.iter().sum();
        assert!((sum - 100.0).abs() < 1e-9);

        let neg = allocate_hamilton(-100.0, &[1.0, 1.0, 1.0], 2).unwrap();
        assert_eq!(neg, vec![-33.34, -33.33, -33.33]);
    }

    #[test]
    fn test_reciprocal_allocation_exact() {
        let mut costs = BTreeMap::new();
        costs.insert("IT".into(), 100000.0);
        costs.insert("HR".into(), 80000.0);
        costs.insert("Sales".into(), 500000.0);
        costs.insert("Factory".into(), 700000.0);

        let mut it_map = BTreeMap::new();
        it_map.insert("HR".into(), 0.2);
        it_map.insert("Sales".into(), 0.5);
        it_map.insert("Factory".into(), 0.3);

        let mut hr_map = BTreeMap::new();
        hr_map.insert("IT".into(), 0.1);
        hr_map.insert("Sales".into(), 0.4);
        hr_map.insert("Factory".into(), 0.5);

        let mut matrix = BTreeMap::new();
        matrix.insert("IT".into(), it_map);
        matrix.insert("HR".into(), hr_map);

        let res = allocate_reciprocal(&costs, &matrix, 2).unwrap();
        // Exact closed-form: IT = 100000 + 0.1*HR, HR = 80000 + 0.2*IT => 0.98*IT = 108000 => IT = 110204.08, HR = 102040.82
        assert!((res.reciprocated_service_costs["IT"] - 110204.08).abs() < 0.02);
        assert!((res.reciprocated_service_costs["HR"] - 102040.82).abs() < 0.02);
        assert_eq!(res.conservation_diff, 0.0);
        assert_eq!(res.total_final_operating_cost, 1380000.0);
    }

    #[test]
    fn test_variance_bridge_telescoping() {
        let items = vec![
            BridgeItemInput { item: "SKU-A".into(), base_qty: 100.0, base_price: 50.0, base_rate: 31.0, actual_qty: 120.0, actual_price: 52.0, actual_rate: 32.0 },
            BridgeItemInput { item: "SKU-B".into(), base_qty: 200.0, base_price: 20.0, base_rate: 31.0, actual_qty: 180.0, actual_price: 21.0, actual_rate: 32.0 },
        ];
        let b = variance_bridge(&items).unwrap();
        assert!(b.residual.abs() < 1e-6);
        let check = b.base_total + b.volume_variance + b.mix_variance + b.price_variance + b.fx_variance;
        assert!((check - b.actual_total).abs() < 1e-2);
    }

    #[test]
    fn test_spread_topdown_with_lock() {
        let res = spread_topdown(
            1200.0,
            &[10.0, 10.0, 20.0, 20.0],
            &[true, false, false, false],
            &[300.0, 0.0, 0.0, 0.0],
            2,
        )
        .unwrap();
        assert_eq!(res[0], 300.0);
        let sum: f64 = res.iter().sum();
        assert!((sum - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn test_period_rollup_fiscal() {
        let periods: Vec<String> = (1..=13)
            .map(|i| {
                if i <= 12 {
                    format!("2025-{:02}", i)
                } else {
                    "2026-01".to_string()
                }
            })
            .collect();
        let values = vec![100.0; 13];
        let rows = period_rollup(&periods, &values, 1).unwrap();
        assert_eq!(rows[11].ytd, 1200.0);
        assert_eq!(rows[11].mat, Some(1200.0));
        assert_eq!(rows[12].ytd, 100.0);
        assert_eq!(rows[12].yoy_diff, Some(0.0));
        assert_eq!(rows[12].yoy_pct, Some(0.0));
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;
    use crate::allocation::*;
    use crate::hierarchy::*;
    use crate::variance::*;

    #[test]
    fn test_waterfall_stepdown_conservation() {
        let mut pools = BTreeMap::new();
        pools.insert("HQ".into(), 1_000_000.0);
        pools.insert("TW".into(), 200_000.0);
        pools.insert("JP".into(), 150_000.0);
        let rules = vec![
            WaterfallRule {
                from: "HQ".into(),
                targets: vec![
                    WaterfallTarget { to: "TW".into(), weight: 60.0 },
                    WaterfallTarget { to: "JP".into(), weight: 40.0 },
                ],
            },
            WaterfallRule {
                from: "TW".into(),
                targets: vec![
                    WaterfallTarget { to: "BU_A".into(), weight: 7.0 },
                    WaterfallTarget { to: "BU_B".into(), weight: 3.0 },
                ],
            },
        ];
        let res = allocate_waterfall(&rules, &pools, 2).unwrap();
        assert_eq!(res.conservation_diff, 0.0);
        assert_eq!(res.final_balances["HQ"], 0.0);
        assert_eq!(res.final_balances["TW"], 0.0);
        assert_eq!(res.final_balances["BU_A"], 560_000.0);
        assert_eq!(res.final_balances["BU_B"], 240_000.0);
        assert_eq!(res.final_balances["JP"], 550_000.0);
    }

    #[test]
    fn test_reciprocal_closed_loop_rejected() {
        let mut costs = BTreeMap::new();
        costs.insert("A".into(), 100.0);
        costs.insert("B".into(), 100.0);
        costs.insert("Op".into(), 500.0);
        let mut a = BTreeMap::new();
        a.insert("B".into(), 1.0);
        let mut b = BTreeMap::new();
        b.insert("A".into(), 1.0);
        let mut mat = BTreeMap::new();
        mat.insert("A".into(), a);
        mat.insert("B".into(), b);
        assert!(allocate_reciprocal(&costs, &mat, 2).is_err());
    }

    #[test]
    fn test_ratio_zero_denominator_safe() {
        let nodes = vec![
            HierarchyNode { id: "rev".into(), parent: None, op: "+".into(), weight: 1.0, label: None, numerator: None, denominator: None },
            HierarchyNode { id: "gp".into(), parent: Some("rev".into()), op: "+".into(), weight: 1.0, label: None, numerator: None, denominator: None },
            HierarchyNode { id: "gm".into(), parent: Some("rev".into()), op: "ratio".into(), weight: 1.0, label: None, numerator: Some("gp".into()), denominator: Some("rev".into()) },
        ];
        let leaves = BTreeMap::new();
        let rows = rollup_hierarchy(&nodes, &leaves).unwrap();
        let gm = rows.iter().find(|r| r.id == "gm").unwrap();
        assert_eq!(gm.value, None);
    }

    #[test]
    fn test_pvm_and_fx_exact() {
        let pvm = variance_pvm(100.0, 50.0, 120.0, 55.0);
        assert_eq!(pvm.base_revenue, 5000.0);
        assert_eq!(pvm.actual_revenue, 6600.0);
        assert_eq!(pvm.volume_variance, 1000.0);
        assert_eq!(pvm.price_variance, 500.0);
        assert_eq!(pvm.interaction_variance, 100.0);
        assert_eq!(pvm.residual, 0.0);

        let fx = variance_fx(1000.0, 31.0, 1100.0, 32.5);
        assert_eq!(fx.constant_currency_variance, 3100.0);
        assert_eq!(fx.fx_variance, 1650.0);
        assert_eq!(fx.total_variance, 4750.0);
        assert_eq!(fx.residual, 0.0);
    }

    #[test]
    fn test_whatif_sensitivity_grid() {
        let base = WhatIfBase {
            revenue: 1_000_000.0,
            variable_cost_ratio: 0.60,
            fixed_cost: 250_000.0,
            fx_rate: 1.0,
        };
        let drivers = WhatIfDrivers {
            volume_pct: vec![-0.1, 0.0, 0.1],
            price_pct: vec![0.0, 0.05],
            fx_pct: vec![0.0],
            variable_cost_ratio_delta: vec![0.0],
        };
        let rows = whatif_sensitivity(&base, &drivers).unwrap();
        assert_eq!(rows.len(), 6);
        let base_row = rows.iter().find(|r| r.volume_pct == 0.0 && r.price_pct == 0.0).unwrap();
        assert_eq!(base_row.operating_income, 150_000.0);
        assert_eq!(base_row.operating_income_delta, 0.0);
    }

    #[test]
    fn test_fiscal_year_starting_april() {
        let periods = vec!["2025-04".into(), "2025-05".into(), "2025-06".into(), "2025-07".into()];
        let values = vec![10.0, 20.0, 30.0, 40.0];
        let rows = period_rollup(&periods, &values, 4).unwrap();
        assert_eq!(rows[0].fiscal_year, 2026);
        assert_eq!(rows[0].fiscal_quarter, 1);
        assert_eq!(rows[2].qtd, 60.0);
        assert_eq!(rows[3].fiscal_quarter, 2);
        assert_eq!(rows[3].qtd, 40.0);
        assert_eq!(rows[3].ytd, 100.0);
    }
}
