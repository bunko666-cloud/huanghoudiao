use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Exact conservation allocation using the Largest Remainder (Hamilton) method.
/// Guarantees that the sum of allocated values strictly equals `round(total, decimals)`.
pub fn allocate_hamilton(total: f64, weights: &[f64], decimals: i32) -> Result<Vec<f64>, String> {
    if !total.is_finite() {
        return Err("total must be finite".to_string());
    }
    if weights.is_empty() {
        return Err("weights cannot be empty".to_string());
    }
    let mut sum_w = 0.0f64;
    for (i, &w) in weights.iter().enumerate() {
        if !w.is_finite() || w < 0.0 {
            return Err(format!("weight at index {} must be finite and >= 0", i));
        }
        sum_w += w;
    }
    if sum_w <= 0.0 {
        return Err("sum of weights must be > 0".to_string());
    }

    let dp = decimals.clamp(0, 6);
    let scale = 10f64.powi(dp);
    let target_units = (total * scale).round() as i64;
    let sign: i64 = if target_units < 0 { -1 } else { 1 };
    let abs_target = target_units.unsigned_abs() as i64;

    let mut base = vec![0i64; weights.len()];
    let mut rems: Vec<(usize, f64)> = Vec::with_capacity(weights.len());
    let mut sum_base = 0i64;

    for (i, &w) in weights.iter().enumerate() {
        let exact = (abs_target as f64) * (w / sum_w);
        let floored = exact.floor() as i64;
        base[i] = floored;
        sum_base += floored;
        rems.push((i, exact - (floored as f64)));
    }

    let remainder_units = (abs_target - sum_base) as usize;
    rems.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    for &(idx, _) in rems.iter().take(remainder_units) {
        base[idx] += 1;
    }

    Ok(base
        .into_iter()
        .map(|u| {
            let v = ((u * sign) as f64) / scale;
            if v == -0.0 { 0.0 } else { v }
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallTarget {
    pub to: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallRule {
    pub from: String,
    pub targets: Vec<WaterfallTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallStepLog {
    pub step: usize,
    pub from: String,
    pub to: String,
    pub weight: f64,
    pub share_pct: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallResult {
    pub steps: Vec<WaterfallStepLog>,
    pub final_balances: BTreeMap<String, f64>,
    pub total_input: f64,
    pub total_output: f64,
    pub conservation_diff: f64,
}

pub fn allocate_waterfall(
    rules: &[WaterfallRule],
    pools: &BTreeMap<String, f64>,
    decimals: i32,
) -> Result<WaterfallResult, String> {
    let dp = decimals.clamp(0, 6);
    let mut balances: BTreeMap<String, f64> = pools
        .iter()
        .map(|(k, &v)| (k.clone(), crate::round_dp(v, dp)))
        .collect();
    let total_input: f64 = crate::round_dp(balances.values().sum(), dp);
    let mut steps = Vec::new();

    for (idx, rule) in rules.iter().enumerate() {
        let pool_val = *balances.get(&rule.from).unwrap_or(&0.0);
        if pool_val.abs() < 1e-12 {
            continue;
        }
        let weights: Vec<f64> = rule.targets.iter().map(|t| t.weight).collect();
        let sum_w: f64 = weights.iter().sum();
        let amounts = allocate_hamilton(pool_val, &weights, dp)?;
        balances.insert(rule.from.clone(), 0.0);
        for (target, amt) in rule.targets.iter().zip(amounts.into_iter()) {
            let entry = balances.entry(target.to.clone()).or_insert(0.0);
            *entry = crate::round_dp(*entry + amt, dp);
            steps.push(WaterfallStepLog {
                step: idx + 1,
                from: rule.from.clone(),
                to: target.to.clone(),
                weight: target.weight,
                share_pct: crate::round_dp((target.weight / sum_w) * 100.0, 4),
                amount: amt,
            });
        }
    }

    let total_output: f64 = crate::round_dp(balances.values().sum(), dp);
    let conservation_diff = crate::round_dp(total_output - total_input, dp);

    Ok(WaterfallResult {
        steps,
        final_balances: balances,
        total_input,
        total_output,
        conservation_diff,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReciprocalAllocationRow {
    pub from: String,
    pub to: String,
    pub share: f64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReciprocalResult {
    pub reciprocated_service_costs: BTreeMap<String, f64>,
    pub allocations: Vec<ReciprocalAllocationRow>,
    pub final_operating_costs: BTreeMap<String, f64>,
    pub total_direct_cost: f64,
    pub total_final_operating_cost: f64,
    pub conservation_diff: f64,
}

/// Solve Ax = b via Gaussian elimination with partial pivoting.
fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Result<Vec<f64>, String> {
    let n = b.len();
    for col in 0..n {
        let mut pivot_row = col;
        let mut max_val = a[col][col].abs();
        for row in (col + 1)..n {
            let v = a[row][col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = row;
            }
        }
        if max_val < 1e-12 {
            return Err(
                "reciprocal service matrix is singular or non-convergent (check if service departments form a closed loop with 0% to operating departments)".to_string(),
            );
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let pivot = a[col][col];
        for row in (col + 1)..n {
            let factor = a[row][col] / pivot;
            if factor.abs() < 1e-15 {
                continue;
            }
            for k in col..n {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }

    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let mut sum = b[row];
        for k in (row + 1)..n {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Ok(x)
}

/// Reciprocal (simultaneous equation) cost allocation for mutually-serving departments.
/// `service_matrix`: map of service_dept -> { recipient_dept: share }.
pub fn allocate_reciprocal(
    direct_costs: &BTreeMap<String, f64>,
    service_matrix: &BTreeMap<String, BTreeMap<String, f64>>,
    decimals: i32,
) -> Result<ReciprocalResult, String> {
    if service_matrix.is_empty() {
        return Err("service_matrix cannot be empty".to_string());
    }
    let dp = decimals.clamp(0, 6);
    let service_depts: Vec<String> = service_matrix.keys().cloned().collect();
    let n = service_depts.len();

    // Normalize outgoing shares per service department (excluding self-service if any)
    let mut norm_shares: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    let mut op_depts_set = std::collections::BTreeSet::new();

    for (dept, targets) in service_matrix {
        let mut total_out = 0.0;
        for (to, &w) in targets {
            if !w.is_finite() || w < 0.0 {
                return Err(format!("invalid share from '{}' to '{}': {}", dept, to, w));
            }
            if to != dept {
                total_out += w;
            }
        }
        if total_out <= 0.0 {
            return Err(format!(
                "service department '{}' has no positive outgoing shares",
                dept
            ));
        }
        let mut normalized = BTreeMap::new();
        for (to, &w) in targets {
            if to == dept || w == 0.0 {
                continue;
            }
            normalized.insert(to.clone(), w / total_out);
            if !service_matrix.contains_key(to) {
                op_depts_set.insert(to.clone());
            }
        }
        norm_shares.insert(dept.clone(), normalized);
    }

    for dept in direct_costs.keys() {
        if !service_matrix.contains_key(dept) {
            op_depts_set.insert(dept.clone());
        }
    }
    let op_depts: Vec<String> = op_depts_set.into_iter().collect();
    if op_depts.is_empty() {
        return Err("no operating departments found to absorb service costs".to_string());
    }

    // Build (I - P_SS^T) x = b
    let mut mat = vec![vec![0.0; n]; n];
    let mut rhs = vec![0.0; n];
    for i in 0..n {
        mat[i][i] = 1.0;
        rhs[i] = *direct_costs.get(&service_depts[i]).unwrap_or(&0.0);
        for j in 0..n {
            if i == j {
                continue;
            }
            let p_j_to_i = norm_shares[&service_depts[j]]
                .get(&service_depts[i])
                .copied()
                .unwrap_or(0.0);
            mat[i][j] -= p_j_to_i;
        }
    }

    let x = solve_linear(mat, rhs)?;

    let mut reciprocated_service_costs = BTreeMap::new();
    for i in 0..n {
        reciprocated_service_costs.insert(service_depts[i].clone(), crate::round_dp(x[i], dp));
    }

    // Compute exact continuous allocations from service departments to operating departments
    let mut exact_alloc_per_op: BTreeMap<String, f64> = BTreeMap::new();
    let mut raw_rows: Vec<(String, String, f64, f64)> = Vec::new();
    for i in 0..n {
        let sdept = &service_depts[i];
        let total_s = x[i];
        for (to, &share) in &norm_shares[sdept] {
            if !service_matrix.contains_key(to) {
                let raw_amt = total_s * share;
                *exact_alloc_per_op.entry(to.clone()).or_insert(0.0) += raw_amt;
                raw_rows.push((sdept.clone(), to.clone(), share, raw_amt));
            }
        }
    }

    let total_service_direct: f64 = service_depts
        .iter()
        .map(|s| crate::round_dp(*direct_costs.get(s).unwrap_or(&0.0), dp))
        .sum();
    let total_service_direct = crate::round_dp(total_service_direct, dp);

    // Conserve total allocated service cost across rows via Hamilton rounding
    let row_weights: Vec<f64> = raw_rows.iter().map(|r| r.3.max(0.0)).collect();
    let allocated_row_amounts = if !row_weights.is_empty() && row_weights.iter().sum::<f64>() > 0.0
    {
        allocate_hamilton(total_service_direct, &row_weights, dp)?
    } else {
        vec![0.0; raw_rows.len()]
    };

    let mut final_operating_costs: BTreeMap<String, f64> = BTreeMap::new();
    for op in &op_depts {
        let base = crate::round_dp(*direct_costs.get(op).unwrap_or(&0.0), dp);
        final_operating_costs.insert(op.clone(), base);
    }

    let mut allocations = Vec::with_capacity(raw_rows.len());
    for ((from, to, share, _), amt) in raw_rows.into_iter().zip(allocated_row_amounts.into_iter()) {
        let entry = final_operating_costs.entry(to.clone()).or_insert(0.0);
        *entry = crate::round_dp(*entry + amt, dp);
        allocations.push(ReciprocalAllocationRow {
            from,
            to,
            share: crate::round_dp(share, 6),
            amount: amt,
        });
    }

    let total_direct_cost = crate::round_dp(
        direct_costs
            .values()
            .map(|&v| crate::round_dp(v, dp))
            .sum(),
        dp,
    );
    let total_final_operating_cost = crate::round_dp(final_operating_costs.values().sum(), dp);
    let conservation_diff = crate::round_dp(total_final_operating_cost - total_direct_cost, dp);

    Ok(ReciprocalResult {
        reciprocated_service_costs,
        allocations,
        final_operating_costs,
        total_direct_cost,
        total_final_operating_cost,
        conservation_diff,
    })
}
