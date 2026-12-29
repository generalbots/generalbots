//! #4838 — bounded WASM ABI for the shared typed pivot-cache planner.
//!
//! The same `types/pivot_cache.rs` `plan_pivot_items` routine and
//! `pivot_cache_codec.rs` protocol used by native XLSX emission are compiled
//! here for `wasm32-unknown-unknown`. Requests and responses use the bounded
//! `gb-pivot-cache-v1` text protocol so the browser Web Worker and native
//! parity tests exchange identical bytes. A plan is cache metadata only: it
//! never writes cells or reports a saved edit.

use std::alloc::{alloc, dealloc, Layout};
use std::slice;

#[path = "../../src/engine/error_literal.rs"]
mod error_literal;

mod engine {
    pub mod value {
        pub use crate::error_literal::canonical_error_literal;

        /// Minimal no-Serde mirror of the native `CellValue` variants used by
        /// `PivotCacheValue::from_cell`; the planner never serializes cells.
        #[derive(Debug, Clone, PartialEq)]
        pub enum CellValue {
            Empty,
            Number(f64),
            Text(String),
            Bool(bool),
            Error(String),
        }
    }
}

#[path = "../../src/types/pivot_cache.rs"]
mod pivot_cache_impl;

mod types {
    pub mod pivot_cache {
        pub use crate::pivot_cache_impl::*;
    }
}

#[path = "../../src/pivot_cache_codec.rs"]
mod pivot_cache_codec;

const MAX_INPUT_BYTES: usize = 512 * 1024;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

#[no_mangle]
pub extern "C" fn gb_sheet_pivot_protocol_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn gb_sheet_pivot_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    match Layout::from_size_align(len, 1) {
        Ok(layout) => {
            // SAFETY: non-zero bounded layout; freed with the same length by
            // gb_sheet_pivot_free. WASM linear memory is single-threaded.
            unsafe { alloc(layout) }
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn gb_sheet_pivot_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 || len > MAX_OUTPUT_BYTES {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        // SAFETY: the host passes a pointer/length returned by
        // gb_sheet_pivot_alloc exactly once.
        unsafe { dealloc(ptr, layout) }
    }
}

/// Dispatches one bounded `gb-pivot-cache-v1` request. Returns the written
/// byte count, a negative required capacity when the output buffer is too
/// small, or -1 for invalid input/encoding. Planner/validation refusals are
/// valid responses (`STATUS refused`), not transport errors.
#[no_mangle]
pub extern "C" fn gb_sheet_pivot_eval(
    input_ptr: *const u8,
    input_len: usize,
    output_ptr: *mut u8,
    output_cap: usize,
) -> i32 {
    if input_ptr.is_null()
        || output_ptr.is_null()
        || input_len == 0
        || input_len > MAX_INPUT_BYTES
        || output_cap == 0
        || output_cap > MAX_OUTPUT_BYTES
    {
        return -1;
    }
    // SAFETY: pointers were validated against the bounded input limit and the
    // host owns both buffers for the duration of the call.
    let input_bytes = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let Ok(input) = std::str::from_utf8(input_bytes) else {
        return -1;
    };
    let Ok(output) = pivot_cache_codec::process_pivot_text(input) else {
        return -1;
    };
    let bytes = output.into_bytes();
    if bytes.len() > output_cap {
        return -(bytes.len().min(i32::MAX as usize) as i32);
    }
    // SAFETY: output_ptr is valid for output_cap bytes and bytes.len() <=
    // output_cap was checked above.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), output_ptr, bytes.len());
    }
    bytes.len() as i32
}
