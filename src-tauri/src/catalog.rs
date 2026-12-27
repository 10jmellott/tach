use crate::models::HardwareCatalog;

const EMBEDDED_CATALOG_JSON: &str = include_str!("../../shared/hardware-catalog.json");

/// Parses the single-source-of-truth hardware catalog embedded at compile time.
pub fn load_embedded_catalog() -> Result<HardwareCatalog, String> {
    serde_json::from_str::<HardwareCatalog>(EMBEDDED_CATALOG_JSON)
        .map_err(|e| format!("Failed to parse embedded hardware-catalog.json: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn embedded_catalog_parses_with_unique_ids_and_full_coverage() {
        let cat = load_embedded_catalog().expect("catalog JSON must parse cleanly");
        assert!(cat.gpus.len() >= 65, "expected >= 65 GPUs, got {}", cat.gpus.len());
        assert!(cat.cpus.len() >= 40, "expected >= 40 CPUs, got {}", cat.cpus.len());
        assert!(cat.chipsets.len() >= 20, "expected >= 20 chipsets, got {}", cat.chipsets.len());
        assert!(cat.memory_kits.len() >= 25, "expected >= 25 memory kits, got {}", cat.memory_kits.len());

        let gpu_ids: HashSet<_> = cat.gpus.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(gpu_ids.len(), cat.gpus.len(), "duplicate GPU id detected");

        let cpu_ids: HashSet<_> = cat.cpus.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(cpu_ids.len(), cat.cpus.len(), "duplicate CPU id detected");

        let chipset_ids: HashSet<_> = cat.chipsets.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(chipset_ids.len(), cat.chipsets.len(), "duplicate chipset id detected");

        let mem_ids: HashSet<_> = cat.memory_kits.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(mem_ids.len(), cat.memory_kits.len(), "duplicate memory kit id detected");

        let gpu_vendors: HashSet<_> = cat.gpus.iter().map(|g| g.vendor.as_str()).collect();
        for expected in ["NVIDIA", "AMD", "Intel", "Apple"] {
            assert!(gpu_vendors.contains(expected), "missing GPU vendor {expected}");
        }
    }
}
