//! In-process plugins. They talk to ports, never to HTTP framework types.

pub mod registry;
pub mod tiangal;
pub mod youtube;

pub use registry::InProcessRegistry;
pub use tiangal::TiangalPlugin;
pub use youtube::YoutubePlugin;

/// Architectural test: this crate's Cargo.toml must not list axum as a dependency.
#[cfg(test)]
mod arch_tests {
    #[test]
    fn t_ar_11_plugins_do_not_depend_on_axum() {
        let toml = include_str!("../Cargo.toml");
        let deps = toml.split("[dependencies]").nth(1).unwrap_or("");
        let deps = deps.split('[').next().unwrap_or(deps);
        assert!(
            !deps.lines().any(|l| l.split('=').next().unwrap_or("").trim() == "axum"),
            "plugins crate must not depend on axum types"
        );
        let needle = format!("use {}::", "axum");
        assert!(!include_str!("lib.rs").contains(&needle));
        assert!(!include_str!("youtube.rs").contains(&needle));
        assert!(!include_str!("tiangal.rs").contains(&needle));
        assert!(!include_str!("registry.rs").contains(&needle));
    }
}
