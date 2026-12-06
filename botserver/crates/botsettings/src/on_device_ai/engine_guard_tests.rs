use super::*;

const NINE_B_Q4: u64 = 5_680_522_464;

fn model() -> ModelFacts {
    ModelFacts {
        bytes: NINE_B_Q4,
        trained_ctx: Some(32_768),
        layers: Some(33),
    }
}

fn gpu(free_mib: u64) -> DeviceFacts {
    DeviceFacts {
        device: "NVIDIA GeForce RTX 4070".to_string(),
        free_mib: Some(free_mib),
    }
}

fn config(
    profile: Profile,
    gpu_layers: GpuPlan,
    ctx_size: u32,
    slots: u32,
    gate_slots: Option<usize>,
) -> EngineConfig {
    EngineConfig {
        model_file: "Qwen3.5-9B-Q4_K_M.gguf".to_string(),
        profile,
        gpu_layers,
        ctx_size,
        slots,
        gate_slots,
        sources: Sources {
            gpu_layers: "config:llm-server-gpu-layers",
            ctx_size: "config:llm-server-ctx-size",
            slots: "launch_plan:PARALLEL_SLOTS",
            gate_slots: "env:GB_LLM_LOCAL_SLOTS",
        },
    }
}

fn service(gpu_layers: GpuPlan, ctx_size: u32) -> EngineConfig {
    config(Profile::Service, gpu_layers, ctx_size, 1, Some(1))
}

fn code(verdict: &Verdict) -> &'static str {
    verdict.refusal().map_or("", |refusal| refusal.code)
}

#[test]
fn a_valid_service_profile_is_ready_and_reports_its_envelope() {
    // 12 GB free: weights + 32k KV cache + buffers is about 10.3 GiB.
    let verdict = evaluate(&service(GpuPlan::Auto, 32_768), &model(), &gpu(12_000));
    assert!(!verdict.is_refused(), "a sized profile must start");
    let envelope = verdict
        .envelope()
        .expect("a ready verdict carries its envelope");
    assert_eq!(envelope.slots, 1);
    assert_eq!(envelope.total_ctx, 32_768);
    assert_eq!(
        envelope.per_slot_ctx, 32_768,
        "one slot sees the whole context"
    );
    assert_eq!(envelope.weights_mib, 5_417);
    assert_eq!(envelope.kv_mib, 4_096, "32k tokens at 128 KiB each");
    assert_eq!(envelope.need_mib, 5_417 + 4_096 + 1_024);
}

#[test]
fn the_context_is_divided_among_the_slots() {
    let two = config(Profile::Service, GpuPlan::Auto, 32_768, 2, Some(2));
    let envelope = evaluate(&two, &model(), &gpu(12_000));
    let envelope = envelope.envelope().expect("fits on a 12 GB card");
    assert_eq!(envelope.total_ctx, 32_768);
    assert_eq!(envelope.per_slot_ctx, 16_384, "llama.cpp splits --ctx-size");

    let four = config(Profile::Service, GpuPlan::Auto, 8_192, 4, Some(4));
    let envelope = evaluate(&four, &model(), &gpu(12_000));
    assert_eq!(
        envelope
            .envelope()
            .expect("4 x 2048 is the floor")
            .per_slot_ctx,
        2_048
    );
}

#[test]
fn a_service_refuses_to_run_every_layer_on_the_processor() {
    let verdict = evaluate(
        &service(GpuPlan::Explicit(0), 32_768),
        &model(),
        &gpu(7_800),
    );
    assert_eq!(code(&verdict), CODE_GPU_OFFLOAD_DISABLED);
    let message = verdict
        .refusal()
        .map(|r| r.message.clone())
        .unwrap_or_default();
    assert!(message.contains("llm-server-gpu-layers"), "{message}");
    assert!(
        message.contains("RTX 4070"),
        "the refusal names the device: {message}"
    );
}

#[test]
fn the_desktop_stays_usable_without_offload() {
    let desktop = config(Profile::Desktop, GpuPlan::Explicit(0), 32_768, 1, None);
    let verdict = evaluate(&desktop, &model(), &gpu(7_800));
    assert!(
        matches!(verdict, Verdict::Warned(_, _)),
        "desktop warns, never refuses"
    );
    assert_eq!(verdict.envelope().map(|e| e.slots), Some(1));
}

#[test]
fn a_desktop_without_a_card_is_only_warned() {
    let desktop = config(Profile::Desktop, GpuPlan::Auto, 8_192, 1, None);
    let verdict = evaluate(&desktop, &model(), &DeviceFacts::none());
    assert!(matches!(verdict, Verdict::Warned(_, _)));
}

#[test]
fn layers_without_an_accelerator_are_refused() {
    let verdict = evaluate(
        &service(GpuPlan::Explicit(20), 32_768),
        &model(),
        &DeviceFacts::none(),
    );
    assert_eq!(code(&verdict), CODE_GPU_LAYERS_WITHOUT_DEVICE);

    let all = evaluate(
        &service(GpuPlan::All, 32_768),
        &model(),
        &DeviceFacts::none(),
    );
    assert_eq!(
        code(&all),
        CODE_GPU_LAYERS_WITHOUT_DEVICE,
        "-1 asks for the card"
    );
}

#[test]
fn a_partial_offload_is_a_warning_on_a_device() {
    let verdict = evaluate(
        &service(GpuPlan::Explicit(20), 32_768),
        &model(),
        &gpu(24_000),
    );
    match verdict {
        Verdict::Warned(_, warnings) => {
            assert!(warnings.iter().any(|w| w.contains("20/33")), "{warnings:?}");
        }
        other => panic!("expected a warning, got {other:?}"),
    }
}

#[test]
fn a_context_above_the_trained_limit_is_refused() {
    let verdict = evaluate(&service(GpuPlan::Auto, 131_072), &model(), &gpu(24_000));
    assert_eq!(code(&verdict), CODE_CTX_ABOVE_TRAINED);
    let refusal = verdict.refusal().expect("refused");
    assert!(refusal.message.contains("32768"), "{}", refusal.message);
}

#[test]
fn an_unknown_trained_context_is_not_a_refusal() {
    let unknown = ModelFacts::from_size(NINE_B_Q4);
    let verdict = evaluate(&service(GpuPlan::Auto, 131_072), &unknown, &gpu(24_000));
    assert!(
        !verdict.is_refused(),
        "without metadata the guard cannot compare"
    );
}

#[test]
fn a_context_below_the_per_slot_floor_is_refused() {
    let tiny = evaluate(&service(GpuPlan::Auto, 1_024), &model(), &gpu(7_800));
    assert_eq!(code(&tiny), CODE_CTX_TOO_SMALL);

    let spread = config(Profile::Service, GpuPlan::Auto, 8_192, 5, Some(5));
    assert_eq!(
        code(&evaluate(&spread, &model(), &gpu(12_000))),
        CODE_CTX_TOO_SMALL,
        "8192 over five slots leaves 1638 tokens per slot"
    );
}

#[test]
fn a_gate_that_admits_more_than_the_engine_runs_is_refused() {
    let over = config(Profile::Service, GpuPlan::Auto, 32_768, 1, Some(4));
    let verdict = evaluate(&over, &model(), &gpu(7_800));
    assert_eq!(code(&verdict), CODE_SLOTS_ABOVE_GATE);
    let refusal = verdict.refusal().expect("refused");
    assert!(
        refusal.message.contains("GB_LLM_LOCAL_SLOTS"),
        "{}",
        refusal.message
    );
}

#[test]
fn a_gate_that_admits_less_is_only_a_warning() {
    let under = config(Profile::Service, GpuPlan::Auto, 32_768, 2, Some(1));
    match evaluate(&under, &model(), &gpu(12_000)) {
        Verdict::Warned(_, warnings) => assert!(
            warnings.iter().any(|w| w.contains("capacity stays unused")),
            "{warnings:?}"
        ),
        other => panic!("expected a warning, got {other:?}"),
    }
}

#[test]
fn memory_is_a_refusal_on_a_service_and_a_warning_on_a_desktop() {
    let service_verdict = evaluate(&service(GpuPlan::Auto, 32_768), &model(), &gpu(6_000));
    assert_eq!(code(&service_verdict), CODE_MEMORY_EXCEEDED);

    let desktop = config(Profile::Desktop, GpuPlan::Auto, 32_768, 1, None);
    match evaluate(&desktop, &model(), &gpu(6_000)) {
        Verdict::Warned(_, warnings) => {
            assert!(
                warnings.iter().any(|w| w.contains("processor")),
                "{warnings:?}"
            )
        }
        other => panic!("the desktop must keep running, got {other:?}"),
    }
}

#[test]
fn every_refusal_is_reported_with_its_code_prefix() {
    for code in CONFIG_CODES {
        let refusal = Refusal {
            code,
            message: "detail".to_string(),
        };
        assert!(
            refusal.describe().starts_with(code),
            "{}",
            refusal.describe()
        );
    }
}

#[test]
fn the_profile_follows_the_product_edition() {
    assert_eq!(
        Profile::from_product(Some("cloud"), false, false),
        Profile::Service
    );
    assert_eq!(
        Profile::from_product(Some("desktop"), false, true),
        Profile::Desktop
    );
    assert_eq!(
        Profile::from_product(Some("os"), false, false),
        Profile::Desktop
    );
    assert_eq!(Profile::from_product(None, true, false), Profile::Desktop);
    assert_eq!(
        Profile::from_product(None, false, false),
        Profile::Service,
        "an authenticated server is a service"
    );
}
