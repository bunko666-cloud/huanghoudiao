use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PvmResult {
    pub base_revenue: f64,
    pub actual_revenue: f64,
    pub total_variance: f64,
    pub volume_variance: f64,
    pub price_variance: f64,
    pub interaction_variance: f64,
    pub residual: f64,
}

/// Exact single-item Price-Volume-Interaction decomposition:
/// base_rev + volume_var + price_var + interaction_var == actual_rev.
pub fn variance_pvm(
    base_qty: f64,
    base_price: f64,
    actual_qty: f64,
    actual_price: f64,
) -> PvmResult {
    let base_revenue = base_qty * base_price;
    let actual_revenue = actual_qty * actual_price;
    let total_variance = actual_revenue - base_revenue;
    let volume_variance = (actual_qty - base_qty) * base_price;
    let price_variance = (actual_price - base_price) * base_qty;
    let interaction_variance = (actual_qty - base_qty) * (actual_price - base_price);
    let residual = total_variance - (volume_variance + price_variance + interaction_variance);

    PvmResult {
        base_revenue: crate::round_dp(base_revenue, 6),
        actual_revenue: crate::round_dp(actual_revenue, 6),
        total_variance: crate::round_dp(total_variance, 6),
        volume_variance: crate::round_dp(volume_variance, 6),
        price_variance: crate::round_dp(price_variance, 6),
        interaction_variance: crate::round_dp(interaction_variance, 6),
        residual: crate::round_dp(residual, 8),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FxVarianceResult {
    pub base_reporting: f64,
    pub actual_constant_currency: f64,
    pub actual_reporting: f64,
    pub total_variance: f64,
    pub constant_currency_variance: f64,
    pub fx_variance: f64,
    pub residual: f64,
}

/// Exact Constant-Currency vs FX decomposition:
/// base_reporting + constant_currency_variance + fx_variance == actual_reporting.
pub fn variance_fx(
    base_local: f64,
    base_rate: f64,
    actual_local: f64,
    actual_rate: f64,
) -> FxVarianceResult {
    let base_reporting = base_local * base_rate;
    let actual_constant_currency = actual_local * base_rate;
    let actual_reporting = actual_local * actual_rate;
    let total_variance = actual_reporting - base_reporting;
    let constant_currency_variance = (actual_local - base_local) * base_rate;
    let fx_variance = actual_local * (actual_rate - base_rate);
    let residual = total_variance - (constant_currency_variance + fx_variance);

    FxVarianceResult {
        base_reporting: crate::round_dp(base_reporting, 6),
        actual_constant_currency: crate::round_dp(actual_constant_currency, 6),
        actual_reporting: crate::round_dp(actual_reporting, 6),
        total_variance: crate::round_dp(total_variance, 6),
        constant_currency_variance: crate::round_dp(constant_currency_variance, 6),
        fx_variance: crate::round_dp(fx_variance, 6),
        residual: crate::round_dp(residual, 8),
    }
}

fn default_rate() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeItemInput {
    pub item: String,
    pub base_qty: f64,
    pub base_price: f64,
    #[serde(default = "default_rate")]
    pub base_rate: f64,
    pub actual_qty: f64,
    pub actual_price: f64,
    #[serde(default = "default_rate")]
    pub actual_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeItemOutput {
    pub item: String,
    pub base_revenue: f64,
    pub actual_revenue: f64,
    pub total_variance: f64,
    pub volume_variance: f64,
    pub mix_variance: f64,
    pub price_variance: f64,
    pub fx_variance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallStep {
    pub label: String,
    pub kind: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceBridgeResult {
    pub base_total: f64,
    pub actual_total: f64,
    pub total_variance: f64,
    pub volume_variance: f64,
    pub mix_variance: f64,
    pub price_variance: f64,
    pub fx_variance: f64,
    pub residual: f64,
    pub waterfall_steps: Vec<WaterfallStep>,
    pub items: Vec<BridgeItemOutput>,
}

/// Exact 4-factor telescoping Portfolio Variance Bridge (Volume + Mix + Price + FX).
/// Guarantees: base_total + volume + mix + price + fx == actual_total (zero residual).
pub fn variance_bridge(inputs: &[BridgeItemInput]) -> Result<VarianceBridgeResult, String> {
    if inputs.is_empty() {
        return Err("items cannot be empty".to_string());
    }

    let q_base_total: f64 = inputs.iter().map(|x| x.base_qty).sum();
    let q_actual_total: f64 = inputs.iter().map(|x| x.actual_qty).sum();

    let mut items_out = Vec::with_capacity(inputs.len());
    let mut sum_base = 0.0;
    let mut sum_actual = 0.0;
    let mut sum_vol = 0.0;
    let mut sum_mix = 0.0;
    let mut sum_price = 0.0;
    let mut sum_fx = 0.0;

    for it in inputs {
        let base_rev = it.base_qty * it.base_price * it.base_rate;
        let actual_rev = it.actual_qty * it.actual_price * it.actual_rate;

        let (vol_var, mix_var) = if q_base_total.abs() > 1e-12 {
            let base_share = it.base_qty / q_base_total;
            let expected_qty_at_base_mix = q_actual_total * base_share;
            let vol = (expected_qty_at_base_mix - it.base_qty) * it.base_price * it.base_rate;
            let mix = (it.actual_qty - expected_qty_at_base_mix) * it.base_price * it.base_rate;
            (vol, mix)
        } else {
            // If total base quantity is 0, all quantity delta is pure volume
            ((it.actual_qty - it.base_qty) * it.base_price * it.base_rate, 0.0)
        };

        let price_var = it.actual_qty * (it.actual_price - it.base_price) * it.base_rate;
        let fx_var = it.actual_qty * it.actual_price * (it.actual_rate - it.base_rate);

        sum_base += base_rev;
        sum_actual += actual_rev;
        sum_vol += vol_var;
        sum_mix += mix_var;
        sum_price += price_var;
        sum_fx += fx_var;

        items_out.push(BridgeItemOutput {
            item: it.item.clone(),
            base_revenue: crate::round_dp(base_rev, 4),
            actual_revenue: crate::round_dp(actual_rev, 4),
            total_variance: crate::round_dp(actual_rev - base_rev, 4),
            volume_variance: crate::round_dp(vol_var, 4),
            mix_variance: crate::round_dp(mix_var, 4),
            price_variance: crate::round_dp(price_var, 4),
            fx_variance: crate::round_dp(fx_var, 4),
        });
    }

    let total_var = sum_actual - sum_base;
    let residual = total_var - (sum_vol + sum_mix + sum_price + sum_fx);

    let waterfall_steps = vec![
        WaterfallStep {
            label: "Base".to_string(),
            kind: "total".to_string(),
            value: crate::round_dp(sum_base, 4),
        },
        WaterfallStep {
            label: "Volume".to_string(),
            kind: "delta".to_string(),
            value: crate::round_dp(sum_vol, 4),
        },
        WaterfallStep {
            label: "Mix".to_string(),
            kind: "delta".to_string(),
            value: crate::round_dp(sum_mix, 4),
        },
        WaterfallStep {
            label: "Price".to_string(),
            kind: "delta".to_string(),
            value: crate::round_dp(sum_price, 4),
        },
        WaterfallStep {
            label: "FX".to_string(),
            kind: "delta".to_string(),
            value: crate::round_dp(sum_fx, 4),
        },
        WaterfallStep {
            label: "Actual".to_string(),
            kind: "total".to_string(),
            value: crate::round_dp(sum_actual, 4),
        },
    ];

    Ok(VarianceBridgeResult {
        base_total: crate::round_dp(sum_base, 4),
        actual_total: crate::round_dp(sum_actual, 4),
        total_variance: crate::round_dp(total_var, 4),
        volume_variance: crate::round_dp(sum_vol, 4),
        mix_variance: crate::round_dp(sum_mix, 4),
        price_variance: crate::round_dp(sum_price, 4),
        fx_variance: crate::round_dp(sum_fx, 4),
        residual: crate::round_dp(residual, 8),
        waterfall_steps,
        items: items_out,
    })
}
