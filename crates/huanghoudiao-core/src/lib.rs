pub mod allocation;
pub mod hierarchy;
pub mod planning;
pub mod variance;

use serde::{Deserialize, Serialize};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionInfo {
    pub name: String,
    pub zh_name: String,
    pub version: String,
    pub modules: Vec<String>,
    pub architecture: String,
}

pub fn version() -> &'static str {
    VERSION
}

pub fn info() -> ExtensionInfo {
    ExtensionInfo {
        name: "huanghoudiao".to_string(),
        zh_name: "黃喉貂".to_string(),
        version: VERSION.to_string(),
        modules: vec![
            "hierarchy (signed roll-up + ratio nodes + explain)".to_string(),
            "allocation (Hamilton conservation + step-down waterfall + reciprocal linear solver)"
                .to_string(),
            "variance (exact PVM + constant-currency FX + 4-factor telescoping waterfall bridge)"
                .to_string(),
            "planning (top-down spreading with hold/lock + what-if sensitivity + fiscal YTD/QTD/MAT/MoM/YoY)"
                .to_string(),
        ],
        architecture: "pure-Rust 3-crate (core + PG 19 pgrx + standalone CLI), PG native standard types".to_string(),
    }
}

pub(crate) fn round_dp(value: f64, decimals: i32) -> f64 {
    let d = decimals.clamp(0, 8);
    let factor = 10f64.powi(d);
    let rounded = (value * factor).round() / factor;
    if rounded == -0.0 {
        0.0
    } else {
        rounded
    }
}
