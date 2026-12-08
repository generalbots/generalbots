use super::*;

fn gpu(free_mib: u64) -> Device {
    Device {
        name: "NVIDIA GeForce RTX 4070".to_string(),
        present: true,
        free_mib: Some(free_mib),
    }
}

fn raw<'a>(gpu_layers: &'a str, parallel: &'a str, ctx_size: &'a str) -> RawConfig<'a> {
    RawConfig {
        model_file: "Qwen3.5-9B-Q4_K_M.gguf",
        gpu_layers,
        parallel,
        ctx_size,
        profile: Profile::Service,
        gate_slots: Some(1),
    }
}

#[test]
fn a_valid_service_profile_passes_with_its_values() {
    let mut config = raw("33", "2", "32768");
    config.gate_slots = Some(2);
    let plan = check(&config, &gpu(7_800)).expect("a sized configuration must start");
    assert_eq!(plan.gpu_layers, 33);
    assert_eq!(plan.parallel, 2);
    assert_eq!(plan.ctx_size, 32_768);
    assert_eq!(
        plan.ctx_size / plan.parallel,
        16_384,
        "context is per engine, not per slot"
    );
}

#[test]
fn gate_capacity_parser_rejects_values_that_would_silently_fall_back() {
    assert_eq!(super::parse_gate_slots("3"), Ok(3));
    assert!(super::parse_gate_slots("0").is_err());
    assert!(super::parse_gate_slots("not-a-number").is_err());
}

#[test]
fn gate_capacity_validation_distinguishes_unset_from_invalid() {
    assert_eq!(super::validate_gate_slots(None), Ok(None));
    assert_eq!(super::validate_gate_slots(Some(" 3 ")), Ok(Some(3)));
    assert!(super::validate_gate_slots(Some("0")).is_err());
    assert!(super::validate_gate_slots(Some("oops")).is_err());
}

#[test]
fn a_service_refuses_to_run_every_layer_on_the_processor() {
    let refusal = check(&raw("0", "1", "32000"), &gpu(7_800)).expect_err("must refuse");
    assert!(refusal.starts_with(CODE_GPU_OFFLOAD_DISABLED), "{refusal}");
    assert!(
        refusal.contains("RTX 4070"),
        "the refusal names the device: {refusal}"
    );
}

#[test]
fn the_desktop_keeps_running_without_offload() {
    let mut config = raw("0", "1", "8192");
    config.profile = Profile::Desktop;
    config.gate_slots = None;
    let plan = check(&config, &gpu(7_800)).expect("the desktop stays usable");
    assert_eq!(plan.gpu_layers, 0);
}

#[test]
fn layers_without_an_accelerator_are_refused() {
    let refusal = check(&raw("20", "1", "32000"), &Device::none()).expect_err("must refuse");
    assert!(
        refusal.starts_with(CODE_GPU_LAYERS_WITHOUT_DEVICE),
        "{refusal}"
    );
}

#[test]
fn an_invalid_layer_count_is_refused() {
    let refusal = check(&raw("many", "1", "32000"), &gpu(7_800)).expect_err("must refuse");
    assert!(refusal.starts_with(CODE_GPU_LAYERS_INVALID), "{refusal}");
}

#[test]
fn a_context_below_the_per_slot_floor_is_refused() {
    let small = check(&raw("33", "1", "1024"), &gpu(7_800)).expect_err("must refuse");
    assert!(small.starts_with(CODE_CTX_TOO_SMALL), "{small}");

    let mut spread = raw("33", "5", "8192");
    spread.gate_slots = Some(5);
    let spread = check(&spread, &gpu(24_000)).expect_err("must refuse");
    assert!(spread.starts_with(CODE_CTX_TOO_SMALL), "{spread}");
}

#[test]
fn an_invalid_context_or_slot_count_is_refused() {
    assert!(check(&raw("33", "1", "lots"), &gpu(7_800))
        .expect_err("must refuse")
        .starts_with(CODE_CTX_INVALID));
    assert!(check(&raw("33", "0", "32000"), &gpu(7_800))
        .expect_err("must refuse")
        .starts_with(CODE_PARALLEL_INVALID));
    assert!(check(&raw("33", "many", "32000"), &gpu(7_800))
        .expect_err("must refuse")
        .starts_with(CODE_PARALLEL_INVALID));
}

#[test]
fn a_gate_that_admits_more_than_the_engine_runs_is_refused() {
    let mut config = raw("33", "1", "32000");
    config.gate_slots = Some(4);
    let refusal = check(&config, &gpu(7_800)).expect_err("must refuse");
    assert!(refusal.starts_with(CODE_SLOTS_ABOVE_GATE), "{refusal}");
    assert!(refusal.contains(GATE_SLOTS_ENV), "{refusal}");
}

#[test]
fn a_gate_that_admits_less_still_starts() {
    let mut config = raw("33", "2", "32768");
    config.gate_slots = Some(1);
    assert!(
        check(&config, &gpu(12_000)).is_ok(),
        "under-admission only warns"
    );
}

#[test]
fn a_machine_without_nvidia_smi_reports_no_device() {
    let parsed = parse_device_line("NVIDIA GeForce RTX 4070, 4401");
    let parsed = parsed.expect("a device line");
    assert_eq!(parsed.name, "NVIDIA GeForce RTX 4070");
    assert!(parsed.present);
    assert_eq!(parsed.free_mib, Some(4_401));

    let unknown_free = parse_device_line("NVIDIA GeForce RTX 4070, [N/A]").expect("a device line");
    assert!(
        unknown_free.present,
        "the card answered even without a free figure"
    );
    assert_eq!(unknown_free.free_mib, None);

    assert_eq!(parse_device_line(""), None);
    assert_eq!(parse_device_line("   \n"), None);
    assert_eq!(parse_device_line("no comma here"), None);
}
