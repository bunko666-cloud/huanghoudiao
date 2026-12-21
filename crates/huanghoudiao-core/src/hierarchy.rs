use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

fn default_op() -> String {
    "+".to_string()
}

fn default_weight() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchyNode {
    pub id: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default = "default_op")]
    pub op: String,
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub numerator: Option<String>,
    #[serde(default)]
    pub denominator: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub valid: bool,
    pub node_count: usize,
    pub root_count: usize,
    pub max_depth: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollupRow {
    pub id: String,
    pub parent: Option<String>,
    pub label: String,
    pub depth: usize,
    pub op: String,
    pub is_leaf: bool,
    pub own_value: f64,
    pub value: Option<f64>,
    pub ratio_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contributor {
    pub id: String,
    pub label: String,
    pub op: String,
    pub weight: f64,
    pub child_value: f64,
    pub signed_contribution: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplainResult {
    pub id: String,
    pub label: String,
    pub op: String,
    pub own_value: f64,
    pub value: Option<f64>,
    pub formula: String,
    pub contributors: Vec<Contributor>,
}

fn is_valid_op(op: &str) -> bool {
    matches!(op, "+" | "-" | "~" | "ratio")
}

pub fn validate_hierarchy(nodes: &[HierarchyNode]) -> ValidationResult {
    let mut errors = Vec::new();
    let mut id_set = HashSet::new();
    let mut parent_map: HashMap<&str, Option<&str>> = HashMap::new();
    let mut children_map: HashMap<&str, Vec<&str>> = HashMap::new();

    for n in nodes {
        if n.id.trim().is_empty() {
            errors.push("node has empty id".to_string());
            continue;
        }
        if !id_set.insert(n.id.as_str()) {
            errors.push(format!("duplicate node id '{}'", n.id));
        }
        if !is_valid_op(&n.op) {
            errors.push(format!(
                "node '{}' has invalid op '{}' (expected '+', '-', '~', or 'ratio')",
                n.id, n.op
            ));
        }
        if !n.weight.is_finite() {
            errors.push(format!("node '{}' has non-finite weight", n.id));
        }
        parent_map.insert(n.id.as_str(), n.parent.as_deref());
    }

    let mut roots = Vec::new();
    for n in nodes {
        if let Some(ref p) = n.parent {
            if !id_set.contains(p.as_str()) {
                errors.push(format!(
                    "node '{}' references missing parent '{}'",
                    n.id, p
                ));
            } else if p == &n.id {
                errors.push(format!("node '{}' cannot be its own parent", n.id));
            } else {
                children_map.entry(p.as_str()).or_default().push(n.id.as_str());
            }
        } else {
            roots.push(n.id.as_str());
        }

        if n.op == "ratio" {
            match (&n.numerator, &n.denominator) {
                (Some(num), Some(den)) => {
                    if !id_set.contains(num.as_str()) {
                        errors.push(format!(
                            "ratio node '{}' references missing numerator '{}'",
                            n.id, num
                        ));
                    }
                    if !id_set.contains(den.as_str()) {
                        errors.push(format!(
                            "ratio node '{}' references missing denominator '{}'",
                            n.id, den
                        ));
                    }
                }
                _ => {
                    errors.push(format!(
                        "ratio node '{}' must specify both numerator and denominator",
                        n.id
                    ));
                }
            }
        }
    }

    // Cycle detection by walking parent pointers
    let mut visited_global: HashSet<&str> = HashSet::new();
    let mut max_depth = 0usize;
    for n in nodes {
        if visited_global.contains(n.id.as_str()) {
            continue;
        }
        let mut path = HashSet::new();
        let mut cur = Some(n.id.as_str());
        let mut depth = 0usize;
        while let Some(c) = cur {
            if !path.insert(c) {
                errors.push(format!("cycle detected involving node '{}'", c));
                break;
            }
            if let Some(Some(p)) = parent_map.get(c) {
                if id_set.contains(*p) {
                    depth += 1;
                    cur = Some(*p);
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        for p in path {
            visited_global.insert(p);
        }
        if depth > max_depth {
            max_depth = depth;
        }
    }

    ValidationResult {
        valid: errors.is_empty(),
        node_count: nodes.len(),
        root_count: roots.len(),
        max_depth,
        errors,
    }
}

pub fn rollup_hierarchy(
    nodes: &[HierarchyNode],
    leaf_values: &BTreeMap<String, f64>,
) -> Result<Vec<RollupRow>, String> {
    let val = validate_hierarchy(nodes);
    if !val.valid {
        return Err(format!("invalid hierarchy: {}", val.errors.join("; ")));
    }

    let node_by_id: HashMap<&str, &HierarchyNode> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut children_map: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut roots: Vec<&str> = Vec::new();
    for n in nodes {
        if let Some(ref p) = n.parent {
            children_map.entry(p.as_str()).or_default().push(n.id.as_str());
        } else {
            roots.push(n.id.as_str());
        }
    }

    // Compute depths and post-order traversal
    let mut depth_map: HashMap<&str, usize> = HashMap::new();
    let mut post_order: Vec<&str> = Vec::with_capacity(nodes.len());
    let mut pre_order: Vec<&str> = Vec::with_capacity(nodes.len());

    fn dfs<'a>(
        id: &'a str,
        depth: usize,
        children_map: &HashMap<&'a str, Vec<&'a str>>,
        depth_map: &mut HashMap<&'a str, usize>,
        pre_order: &mut Vec<&'a str>,
        post_order: &mut Vec<&'a str>,
    ) {
        depth_map.insert(id, depth);
        pre_order.push(id);
        if let Some(ch) = children_map.get(id) {
            for &c in ch {
                dfs(c, depth + 1, children_map, depth_map, pre_order, post_order);
            }
        }
        post_order.push(id);
    }

    for &r in &roots {
        dfs(
            r,
            0,
            &children_map,
            &mut depth_map,
            &mut pre_order,
            &mut post_order,
        );
    }

    // Bottom-up additive roll-up for non-ratio nodes
    let mut computed: HashMap<&str, Option<f64>> = HashMap::with_capacity(nodes.len());
    for &id in &post_order {
        let node = node_by_id[id];
        if node.op == "ratio" {
            computed.insert(id, None);
            continue;
        }
        let own = *leaf_values.get(id).unwrap_or(&0.0);
        let mut total = own;
        if let Some(ch) = children_map.get(id) {
            for &cid in ch {
                let cnode = node_by_id[cid];
                if cnode.op == "ratio" || cnode.op == "~" {
                    continue;
                }
                let cval = computed.get(cid).and_then(|v| *v).unwrap_or(0.0);
                let signed = match cnode.op.as_str() {
                    "+" => cval * cnode.weight,
                    "-" => -cval * cnode.weight,
                    _ => 0.0,
                };
                total += signed;
            }
        }
        computed.insert(id, Some(total));
    }

    // Evaluate ratio nodes after all additive roll-ups complete
    for n in nodes {
        if n.op == "ratio" {
            let num_id = n.numerator.as_deref().unwrap_or("");
            let den_id = n.denominator.as_deref().unwrap_or("");
            let num_v = computed.get(num_id).and_then(|v| *v);
            let den_v = computed.get(den_id).and_then(|v| *v);
            let ratio = match (num_v, den_v) {
                (Some(nv), Some(dv)) if dv.abs() > 1e-15 => Some(nv / dv),
                _ => None,
            };
            computed.insert(n.id.as_str(), ratio);
        }
    }

    let mut out = Vec::with_capacity(pre_order.len());
    for &id in &pre_order {
        let node = node_by_id[id];
        let own_value = *leaf_values.get(id).unwrap_or(&0.0);
        let has_additive_child = children_map
            .get(id)
            .map(|ch| ch.iter().any(|&c| node_by_id[c].op != "ratio"))
            .unwrap_or(false);
        let val_opt = computed.get(id).and_then(|v| *v);
        let ratio_pct = if node.op == "ratio" {
            val_opt.map(|r| crate::round_dp(r * 100.0, 4))
        } else {
            None
        };
        out.push(RollupRow {
            id: node.id.clone(),
            parent: node.parent.clone(),
            label: node.label.clone().unwrap_or_else(|| node.id.clone()),
            depth: *depth_map.get(id).unwrap_or(&0),
            op: node.op.clone(),
            is_leaf: !has_additive_child && node.op != "ratio",
            own_value,
            value: val_opt.map(|v| crate::round_dp(v, 6)),
            ratio_pct,
        });
    }

    Ok(out)
}

pub fn explain_node(
    nodes: &[HierarchyNode],
    leaf_values: &BTreeMap<String, f64>,
    target_id: &str,
) -> Result<ExplainResult, String> {
    let rows = rollup_hierarchy(nodes, leaf_values)?;
    let row_map: HashMap<&str, &RollupRow> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let node_map: HashMap<&str, &HierarchyNode> =
        nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let target_node = node_map
        .get(target_id)
        .ok_or_else(|| format!("target node '{}' not found", target_id))?;
    let target_row = row_map[target_id];

    if target_node.op == "ratio" {
        let num_id = target_node.numerator.as_deref().unwrap_or("");
        let den_id = target_node.denominator.as_deref().unwrap_or("");
        let num_val = row_map.get(num_id).and_then(|r| r.value).unwrap_or(0.0);
        let den_val = row_map.get(den_id).and_then(|r| r.value).unwrap_or(0.0);
        return Ok(ExplainResult {
            id: target_node.id.clone(),
            label: target_row.label.clone(),
            op: "ratio".to_string(),
            own_value: 0.0,
            value: target_row.value,
            formula: format!("{} ({}) / {} ({})", num_id, num_val, den_id, den_val),
            contributors: vec![
                Contributor {
                    id: num_id.to_string(),
                    label: row_map.get(num_id).map(|r| r.label.clone()).unwrap_or_default(),
                    op: "numerator".to_string(),
                    weight: 1.0,
                    child_value: num_val,
                    signed_contribution: num_val,
                },
                Contributor {
                    id: den_id.to_string(),
                    label: row_map.get(den_id).map(|r| r.label.clone()).unwrap_or_default(),
                    op: "denominator".to_string(),
                    weight: 1.0,
                    child_value: den_val,
                    signed_contribution: den_val,
                },
            ],
        });
    }

    let mut contributors = Vec::new();
    let mut parts = Vec::new();
    if target_row.own_value.abs() > 1e-15 {
        parts.push(format!("own({})", target_row.own_value));
    }

    for n in nodes {
        if n.parent.as_deref() == Some(target_id) {
            if n.op == "ratio" {
                continue;
            }
            let cval = row_map.get(n.id.as_str()).and_then(|r| r.value).unwrap_or(0.0);
            let contrib = match n.op.as_str() {
                "+" => cval * n.weight,
                "-" => -cval * n.weight,
                _ => 0.0,
            };
            if n.op != "~" {
                if (n.weight - 1.0).abs() < 1e-12 {
                    parts.push(format!("{} {}({})", n.op, n.id, cval));
                } else {
                    parts.push(format!("{} {}*{}({})", n.op, n.weight, n.id, cval));
                }
            }
            contributors.push(Contributor {
                id: n.id.clone(),
                label: n.label.clone().unwrap_or_else(|| n.id.clone()),
                op: n.op.clone(),
                weight: n.weight,
                child_value: cval,
                signed_contribution: crate::round_dp(contrib, 6),
            });
        }
    }

    let formula = if parts.is_empty() {
        format!("leaf({})", target_row.own_value)
    } else {
        parts.join(" ")
    };

    Ok(ExplainResult {
        id: target_node.id.clone(),
        label: target_row.label.clone(),
        op: target_node.op.clone(),
        own_value: target_row.own_value,
        value: target_row.value,
        formula,
        contributors,
    })
}
