use super::*;

fn push_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_u64(buffer: &mut Vec<u8>, value: u64) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_string(buffer: &mut Vec<u8>, value: &str) {
    push_u64(buffer, value.len() as u64);
    buffer.extend_from_slice(value.as_bytes());
}

const TYPE_U32: u32 = 4;
const TYPE_STRING: u32 = 8;
const TYPE_ARRAY: u32 = 9;

/// A GGUF v3 header with an architecture, an array (which the reader must
/// skip), the trained context and the block count.
fn gguf(version: u32, entries: &[(&str, u32)], trained_ctx: Option<u32>) -> Vec<u8> {
    let mut buffer = Vec::new();
    buffer.extend_from_slice(b"GGUF");
    push_u32(&mut buffer, version);
    push_u64(&mut buffer, 0);
    push_u64(
        &mut buffer,
        entries.len() as u64 + u64::from(trained_ctx.is_some()) * 2 + 2,
    );
    push_string(&mut buffer, "general.architecture");
    push_u32(&mut buffer, TYPE_STRING);
    push_string(&mut buffer, "qwen3");
    // A tokenizer array before the values the guard wants: skipping it must
    // keep the reader aligned.
    push_string(&mut buffer, "tokenizer.ggml.tokens");
    push_u32(&mut buffer, TYPE_ARRAY);
    push_u32(&mut buffer, TYPE_STRING);
    push_u64(&mut buffer, 2);
    push_string(&mut buffer, "<s>");
    push_string(&mut buffer, "</s>");
    for (key, value_type) in entries {
        push_string(&mut buffer, key);
        push_u32(&mut buffer, *value_type);
        push_u32(&mut buffer, 20_480);
    }
    if trained_ctx.is_some() {
        push_string(&mut buffer, "qwen3.context_length");
        push_u32(&mut buffer, TYPE_U32);
        push_u32(&mut buffer, trained_ctx.unwrap_or(0));
        push_string(&mut buffer, "qwen3.block_count");
        push_u32(&mut buffer, TYPE_U32);
        push_u32(&mut buffer, 33);
    }
    buffer
}

#[test]
fn reads_the_trained_context_and_the_layer_count() {
    let bytes = gguf(3, &[("qwen3.embedding_length", TYPE_U32)], Some(32_768));
    let facts = read_gguf_facts(bytes.as_slice()).expect("a valid GGUF header");
    assert_eq!(facts.trained_ctx, Some(32_768));
    assert_eq!(facts.layers, Some(33));
}

#[test]
fn a_file_that_is_not_gguf_yields_nothing() {
    assert_eq!(read_gguf_facts(b"ONNX".as_slice()), None);
    assert_eq!(read_gguf_facts(&[][..]), None);
}

#[test]
fn an_unknown_version_yields_nothing() {
    let bytes = gguf(1, &[], None);
    assert_eq!(read_gguf_facts(bytes.as_slice()), None);
}

#[test]
fn a_truncated_header_yields_nothing_instead_of_a_panic() {
    let bytes = gguf(3, &[], Some(8_192));
    for cut in [4, 8, 16, 24, 40, bytes.len() - 1] {
        let partial = &bytes[..cut.min(bytes.len())];
        assert_eq!(read_gguf_facts(partial), None, "cut at {cut}");
    }
}

#[test]
fn a_header_without_context_metadata_yields_no_context() {
    let bytes = gguf(3, &[("qwen3.embedding_length", TYPE_U32)], None);
    let facts = read_gguf_facts(bytes.as_slice()).expect("a valid GGUF header");
    assert_eq!(facts.trained_ctx, None);
    assert_eq!(facts.layers, None);
}

#[test]
fn facts_are_read_from_a_real_file_when_one_is_present() {
    let path = "/tmp/opencode/3284-metadata-test.gguf";
    let bytes = gguf(3, &[], Some(4_096));
    if std::fs::write(path, &bytes).is_err() {
        return;
    }
    let facts = read_facts(path).expect("the file we just wrote");
    assert_eq!(facts.trained_ctx, Some(4_096));
    assert!(std::fs::remove_file(path).is_ok());
}
