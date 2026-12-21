use clap::{Parser, Subcommand};
use huanghoudiao_core::{
    allocation::{allocate_hamilton, allocate_reciprocal, allocate_waterfall, WaterfallRule},
    hierarchy::{explain_node, rollup_hierarchy, validate_hierarchy, HierarchyNode},
    planning::{period_rollup, spread_topdown, whatif_sensitivity, WhatIfBase, WhatIfDrivers},
    variance::{variance_bridge, variance_fx, variance_pvm, BridgeItemInput},
};
use std::collections::BTreeMap;
use std::fs;
use std::process;

#[derive(Parser)]
#[command(
    name = "huanghoudiao",
    version,
    about = "Yellow-throated Marten (黃喉貂) — EPM planning, hierarchy roll-up, cost allocation, and variance bridge CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print extension metadata and module list
    Info,
    /// Validate a signed account/org hierarchy JSON file or inline string
    HierarchyValidate {
        /// JSON string or @filepath
        nodes: String,
    },
    /// Execute bottom-up signed hierarchy roll-up with ratio recomputation
    HierarchyRollup {
        nodes: String,
        leaves: String,
    },
    /// Explain how a specific hierarchy node was computed
    HierarchyExplain {
        nodes: String,
        leaves: String,
        target: String,
    },
    /// Exact conservation allocation (Hamilton / Largest Remainder method)
    Allocate {
        #[arg(long)]
        total: f64,
        #[arg(long, value_delimiter = ',')]
        weights: Vec<f64>,
        #[arg(long, default_value_t = 2)]
        decimals: i32,
    },
    /// Multi-step waterfall (step-down) allocation
    Waterfall {
        rules: String,
        pools: String,
        #[arg(long, default_value_t = 2)]
        decimals: i32,
    },
    /// Reciprocal (simultaneous linear equation) service-department allocation
    Reciprocal {
        direct_costs: String,
        service_matrix: String,
        #[arg(long, default_value_t = 2)]
        decimals: i32,
    },
    /// Single-item Price-Volume-Interaction variance decomposition
    VariancePvm {
        #[arg(long)]
        base_qty: f64,
        #[arg(long)]
        base_price: f64,
        #[arg(long)]
        actual_qty: f64,
        #[arg(long)]
        actual_price: f64,
    },
    /// Constant-Currency vs FX variance decomposition
    VarianceFx {
        #[arg(long)]
        base_local: f64,
        #[arg(long)]
        base_rate: f64,
        #[arg(long)]
        actual_local: f64,
        #[arg(long)]
        actual_rate: f64,
    },
    /// Multi-item 4-factor telescoping variance bridge (Volume + Mix + Price + FX)
    VarianceBridge {
        items: String,
    },
    /// Top-down budget spreading with Hold/Lock support
    Spread {
        #[arg(long)]
        total: f64,
        #[arg(long, value_delimiter = ',')]
        weights: Vec<f64>,
        #[arg(long, value_delimiter = ',')]
        locked: Vec<bool>,
        #[arg(long, value_delimiter = ',')]
        locked_values: Vec<f64>,
        #[arg(long, default_value_t = 2)]
        decimals: i32,
    },
    /// Multi-driver What-If sensitivity grid
    Whatif {
        base: String,
        drivers: String,
    },
    /// Fiscal period roll-up (YTD, QTD, MAT, MoM, YoY)
    Period {
        #[arg(long, value_delimiter = ',')]
        periods: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        values: Vec<f64>,
        #[arg(long, default_value_t = 1)]
        fy_start: i32,
    },
}

fn load_json_arg(arg: &str) -> Result<String, String> {
    if let Some(path) = arg.strip_prefix('@') {
        fs::read_to_string(path).map_err(|e| format!("failed to read '{}': {}", path, e))
    } else {
        Ok(arg.to_string())
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let val = match cli.command {
        Commands::Info => serde_json::to_value(huanghoudiao_core::info()).unwrap(),
        Commands::HierarchyValidate { nodes } => {
            let s = load_json_arg(&nodes)?;
            let parsed: Vec<HierarchyNode> =
                serde_json::from_str(&s).map_err(|e| e.to_string())?;
            serde_json::to_value(validate_hierarchy(&parsed)).unwrap()
        }
        Commands::HierarchyRollup { nodes, leaves } => {
            let ns = load_json_arg(&nodes)?;
            let ls = load_json_arg(&leaves)?;
            let pn: Vec<HierarchyNode> = serde_json::from_str(&ns).map_err(|e| e.to_string())?;
            let pl: BTreeMap<String, f64> =
                serde_json::from_str(&ls).map_err(|e| e.to_string())?;
            serde_json::to_value(rollup_hierarchy(&pn, &pl)?).unwrap()
        }
        Commands::HierarchyExplain {
            nodes,
            leaves,
            target,
        } => {
            let ns = load_json_arg(&nodes)?;
            let ls = load_json_arg(&leaves)?;
            let pn: Vec<HierarchyNode> = serde_json::from_str(&ns).map_err(|e| e.to_string())?;
            let pl: BTreeMap<String, f64> =
                serde_json::from_str(&ls).map_err(|e| e.to_string())?;
            serde_json::to_value(explain_node(&pn, &pl, &target)?).unwrap()
        }
        Commands::Allocate {
            total,
            weights,
            decimals,
        } => serde_json::to_value(allocate_hamilton(total, &weights, decimals)?).unwrap(),
        Commands::Waterfall {
            rules,
            pools,
            decimals,
        } => {
            let rs = load_json_arg(&rules)?;
            let ps = load_json_arg(&pools)?;
            let pr: Vec<WaterfallRule> = serde_json::from_str(&rs).map_err(|e| e.to_string())?;
            let pp: BTreeMap<String, f64> =
                serde_json::from_str(&ps).map_err(|e| e.to_string())?;
            serde_json::to_value(allocate_waterfall(&pr, &pp, decimals)?).unwrap()
        }
        Commands::Reciprocal {
            direct_costs,
            service_matrix,
            decimals,
        } => {
            let cs = load_json_arg(&direct_costs)?;
            let ms = load_json_arg(&service_matrix)?;
            let pc: BTreeMap<String, f64> =
                serde_json::from_str(&cs).map_err(|e| e.to_string())?;
            let pm: BTreeMap<String, BTreeMap<String, f64>> =
                serde_json::from_str(&ms).map_err(|e| e.to_string())?;
            serde_json::to_value(allocate_reciprocal(&pc, &pm, decimals)?).unwrap()
        }
        Commands::VariancePvm {
            base_qty,
            base_price,
            actual_qty,
            actual_price,
        } => serde_json::to_value(variance_pvm(base_qty, base_price, actual_qty, actual_price))
            .unwrap(),
        Commands::VarianceFx {
            base_local,
            base_rate,
            actual_local,
            actual_rate,
        } => {
            serde_json::to_value(variance_fx(base_local, base_rate, actual_local, actual_rate))
                .unwrap()
        }
        Commands::VarianceBridge { items } => {
            let s = load_json_arg(&items)?;
            let parsed: Vec<BridgeItemInput> =
                serde_json::from_str(&s).map_err(|e| e.to_string())?;
            serde_json::to_value(variance_bridge(&parsed)?).unwrap()
        }
        Commands::Spread {
            total,
            weights,
            locked,
            locked_values,
            decimals,
        } => serde_json::to_value(spread_topdown(
            total,
            &weights,
            &locked,
            &locked_values,
            decimals,
        )?)
        .unwrap(),
        Commands::Whatif { base, drivers } => {
            let bs = load_json_arg(&base)?;
            let ds = load_json_arg(&drivers)?;
            let pb: WhatIfBase = serde_json::from_str(&bs).map_err(|e| e.to_string())?;
            let pd: WhatIfDrivers = serde_json::from_str(&ds).map_err(|e| e.to_string())?;
            serde_json::to_value(whatif_sensitivity(&pb, &pd)?).unwrap()
        }
        Commands::Period {
            periods,
            values,
            fy_start,
        } => serde_json::to_value(period_rollup(&periods, &values, fy_start)?).unwrap(),
    };

    println!("{}", serde_json::to_string_pretty(&val).unwrap());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {}", e);
        process::exit(1);
    }
}
