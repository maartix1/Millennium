//! Stable dependency-first plugin ordering, ported from src/engine/plugin_deps.cc.
//!
//! The function is deliberately independent of plugin discovery, filesystem access,
//! logging, and Steam APIs.

use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PluginDependencies {
    pub name: String,
    /// Dependency specifications such as "other-plugin" or "other-plugin@>=1.2.0".
    pub dependencies: Vec<String>,
}

pub fn index_by_name(plugins: &[PluginDependencies]) -> HashMap<String, usize> {
    let mut indices = HashMap::with_capacity(plugins.len());
    for (index, plugin) in plugins.iter().enumerate() {
        indices.entry(plugin.name.clone()).or_insert(index);
    }
    indices
}

/// Returns plugin indices in stable dependency-first order and the names left in cycles.
///
/// Unknown dependencies are ignored. Duplicate plugin names resolve to their first
/// occurrence as dependency targets. Cyclic nodes are appended in original input order.
pub fn resolve_load_order(plugins: &[PluginDependencies]) -> (Vec<usize>, Vec<String>) {
    let count = plugins.len();
    let indices = index_by_name(plugins);
    let mut dependents = vec![BTreeSet::<usize>::new(); count];
    let mut in_degree = vec![0usize; count];

    for (plugin_index, plugin) in plugins.iter().enumerate() {
        for spec in &plugin.dependencies {
            let name = spec.split('@').next().unwrap_or("");
            if let Some(&dependency_index) = indices.get(name) {
                if dependents[dependency_index].insert(plugin_index) {
                    in_degree[plugin_index] += 1;
                }
            }
        }
    }

    let mut ready = BTreeSet::new();
    for (index, degree) in in_degree.iter().enumerate() {
        if *degree == 0 { ready.insert(index); }
    }

    let mut order = Vec::with_capacity(count);
    while let Some(&current) = ready.iter().next() {
        ready.remove(&current);
        order.push(current);
        for &dependent in &dependents[current] {
            in_degree[dependent] -= 1;
            if in_degree[dependent] == 0 { ready.insert(dependent); }
        }
    }

    let mut cycles = Vec::new();
    for (index, degree) in in_degree.iter().enumerate() {
        if *degree > 0 {
            order.push(index);
            cycles.push(plugins[index].name.clone());
        }
    }
    (order, cycles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(name: &str, dependencies: &[&str]) -> PluginDependencies {
        PluginDependencies { name: name.into(), dependencies: dependencies.iter().map(|s| (*s).into()).collect() }
    }

    #[test]
    fn preserves_input_order_without_dependencies() {
        let p = vec![plugin("a", &[]), plugin("b", &[]), plugin("c", &[])];
        assert_eq!(resolve_load_order(&p), (vec![0, 1, 2], vec![]));
    }

    #[test]
    fn places_dependencies_before_dependents_and_is_stable() {
        let p = vec![plugin("frontend", &["backend@>=1.0.0"]), plugin("independent", &[]), plugin("backend", &[])];
        assert_eq!(resolve_load_order(&p), (vec![1, 2, 0], vec![]));
    }

    #[test]
    fn ignores_missing_dependencies() {
        let p = vec![plugin("a", &["not-installed"]), plugin("b", &[])];
        assert_eq!(resolve_load_order(&p), (vec![0, 1], vec![]));
    }

    #[test]
    fn reports_cycle_nodes_in_original_order() {
        let p = vec![plugin("a", &["b"]), plugin("b", &["a"]), plugin("free", &[])];
        assert_eq!(resolve_load_order(&p), (vec![2, 0, 1], vec!["a".into(), "b".into()]));
    }

    #[test]
    fn first_duplicate_name_is_dependency_target() {
        let p = vec![plugin("dep", &[]), plugin("dep", &[]), plugin("consumer", &["dep"])];
        assert_eq!(resolve_load_order(&p), (vec![0, 1, 2], vec![]));
    }

    #[test]
    fn duplicate_dependency_specs_create_one_edge() {
        let p = vec![plugin("dep", &[]), plugin("consumer", &["dep", "dep@>=1.0.0"])];
        assert_eq!(resolve_load_order(&p), (vec![0, 1], vec![]));
    }
}
