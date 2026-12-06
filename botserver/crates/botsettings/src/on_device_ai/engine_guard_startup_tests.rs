use super::*;

fn config(gpu_layers: GpuPlan, ctx_size: u32, gate_slots: Option<usize>) -> EngineConfig {
    EngineConfig {
        model_file: "Qwen3.5-9B-Q4_K_M.gguf".to_string(),
        profile: Profile::Service,
        gpu_layers,
        ctx_size,
        slots: 1,
        gate_slots,
        sources: Sources {
            gpu_layers: "launch_plan:fit-target",
            ctx_size: "auto:free-vram",
            slots: "launch_plan:PARALLEL_SLOTS",
            gate_slots: "env:GB_LLM_LOCAL_SLOTS",
        },
    }
}

fn model() -> ModelFacts {
    ModelFacts {
        bytes: 5_680_522_464,
        trained_ctx: Some(32_768),
        layers: Some(33),
    }
}

fn gpu() -> DeviceFacts {
    DeviceFacts {
        device: "NVIDIA GeForce RTX 4070".to_string(),
        free_mib: Some(12_800),
    }
}

#[test]
fn layer_counts_parse_like_llama_cpp_flags() {
    assert_eq!(parse_gpu_layers("").ok(), Some(GpuPlan::Auto));
    assert_eq!(parse_gpu_layers("  ").ok(), Some(GpuPlan::Auto));
    assert_eq!(parse_gpu_layers("auto").ok(), Some(GpuPlan::Auto));
    assert_eq!(parse_gpu_layers("-1").ok(), Some(GpuPlan::All));
    assert_eq!(parse_gpu_layers("33").ok(), Some(GpuPlan::Explicit(33)));
    assert_eq!(parse_gpu_layers("0").ok(), Some(GpuPlan::Explicit(0)));
}

#[test]
fn a_layer_count_that_is_not_a_number_is_refused_with_its_own_code() {
    for raw in ["many", "1.5", "-2", "10000"] {
        let refused = parse_gpu_layers(raw).expect_err(raw);
        assert_eq!(refused.code, CODE_GPU_LAYERS_INVALID, "{raw}");
        assert!(refused.message.contains(raw), "{}", refused.message);
    }
}

#[test]
fn the_startup_line_names_every_value_and_its_source() {
    let verdict = engine_guard::evaluate(&config(GpuPlan::Auto, 32_768, Some(1)), &model(), &gpu());
    let line = describe(
        &config(GpuPlan::Auto, 32_768, Some(1)),
        &model(),
        &gpu(),
        &verdict,
    );
    for expected in [
        "profile=service",
        "model=Qwen3.5-9B-Q4_K_M.gguf",
        "ctx=32768 total / 32768 per slot",
        "source=auto:free-vram",
        "gpu_layers=auto",
        "source=launch_plan:fit-target",
        "slots=1",
        "gate_slots=1",
        "source=env:GB_LLM_LOCAL_SLOTS",
        "model_ctx_train=32768",
        "kv=4096 MiB",
        "vram_free=12800 MiB",
        "verdict=ready",
    ] {
        assert!(line.contains(expected), "missing {expected:?} in {line}");
    }
}

#[test]
fn the_startup_line_reports_a_refusal_with_its_code() {
    let config = config(GpuPlan::Explicit(0), 32_768, Some(1));
    let verdict = engine_guard::evaluate(&config, &model(), &gpu());
    let line = describe(&config, &model(), &gpu(), &verdict);
    assert!(
        line.contains("verdict=refused (config_gpu_offload_disabled)"),
        "{line}"
    );
}

#[test]
fn an_unreadable_model_file_yields_no_metadata_but_keeps_its_size() {
    let facts = model_facts("/tmp/opencode/3284-no-such-model.gguf");
    assert_eq!(facts.bytes, 0);
    assert_eq!(facts.trained_ctx, None);
    assert_eq!(facts.layers, None);
}

/// A GGUF file with just enough metadata for the guard.
fn write_model(path: &str, trained_ctx: u32) -> bool {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"GGUF");
    bytes.extend_from_slice(&3_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&1_u64.to_le_bytes());
    let key = "qwen3.context_length";
    bytes.extend_from_slice(&(key.len() as u64).to_le_bytes());
    bytes.extend_from_slice(key.as_bytes());
    bytes.extend_from_slice(&4_u32.to_le_bytes());
    bytes.extend_from_slice(&trained_ctx.to_le_bytes());
    std::fs::write(path, bytes).is_ok()
}

fn desired(path: &str, ctx_size: &str) -> super::super::runtime_ctl::DesiredRuntime {
    super::super::runtime_ctl::DesiredRuntime {
        model_file: "Small-4k-Q4_K_M.gguf".to_string(),
        model_path: path.to_string(),
        server_dir: "/tmp/opencode".to_string(),
        gpu_layers: String::new(),
        ctx_size: ctx_size.to_string(),
    }
}

#[test]
fn a_planned_context_is_capped_to_the_trained_limit_instead_of_refused() {
    assert_eq!(cap_auto_ctx(Some(4_096), 8_192), Some(4_096));
    assert_eq!(
        cap_auto_ctx(Some(32_768), 8_192),
        None,
        "the plan already fits"
    );
    assert_eq!(cap_auto_ctx(None, 8_192), None, "no metadata, no cap");
    assert_eq!(
        cap_auto_ctx(Some(0), 8_192),
        None,
        "a zero window is not a limit"
    );
}

#[test]
fn an_explicit_context_above_the_trained_limit_is_refused() {
    let path = "/tmp/opencode/3284-explicit.gguf";
    if !write_model(path, 4_096) {
        return;
    }
    let original = desired(path, "32768");
    let mut resolved = desired(path, "32768");
    let refusal = check(&original, &mut resolved).expect_err("an explicit context is refused");
    assert!(
        refusal.starts_with(engine_guard::CODE_CTX_ABOVE_TRAINED),
        "{refusal}"
    );
    assert!(std::fs::remove_file(path).is_ok());
}
