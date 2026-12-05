use dlss_studio::core::gpu::*;

#[test]
fn test_is_ada_lovelace_ignores_pci_ids() {
    // The fork classifies by GeForce marketing name only (fail closed): a PCI ID
    // range also covers workstation/compute parts and must never imply Ada.
    assert!(!is_ada_lovelace("Generic Display", 0x10de, 0x2684));
    assert!(!is_ada_lovelace("RTX 3080", 0x10de, 0x2206));
}

#[test]
fn test_is_ada_lovelace_by_name() {
    assert!(is_ada_lovelace("NVIDIA GeForce RTX 4090", 0x10de, 0));
    assert!(is_ada_lovelace("NVIDIA GeForce RTX 4070 Ti", 0x10de, 0));
    // Workstation and other-vendor parts stay unclassified.
    assert!(!is_ada_lovelace("NVIDIA RTX 4000 Ada Generation", 0x10de, 0));
    assert!(!is_ada_lovelace("NVIDIA Quadro RTX 4000 Turing", 0x10de, 0));
    assert!(!is_ada_lovelace("NVIDIA GeForce RTX 4090", 0, 0));
    assert!(!is_ada_lovelace("AMD Radeon RX 7900 XTX", 0x1002, 0x744c));
}

#[test]
fn test_detect_gpus_runs() {
    let gpus = detect_gpus();
    // On systems with a dedicated GPU, gpus will have entries; in any case it executes cleanly
    for gpu in &gpus {
        assert_ne!(gpu.vendor_id, 0x1414, "Basic render driver must be ignored");
        assert!(!gpu.name.is_empty());
    }
}

