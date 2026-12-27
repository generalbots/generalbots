//! Bounded single-request ABI. The worker serializes calls per instance.
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn slides_prepare(length: u32) -> u32 {
    if length == 0 || length as usize > crate::MAX_MESSAGE_BYTES {
        return 0;
    }
    INPUT.with(|slot| {
        let mut input = slot.borrow_mut();
        input.resize(length as usize, 0);
        input.as_mut_ptr() as u32
    })
}

#[no_mangle]
pub extern "C" fn slides_process() -> u32 {
    let result = INPUT.with(|slot| crate::process(&slot.borrow()));
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(code) => {
            match serde_json::to_vec(&serde_json::json!({"error":code,"save":"not-saved"})) {
                Ok(bytes) => bytes,
                Err(_) => return 0,
            }
        }
    };
    OUTPUT.with(|slot| {
        let mut output = slot.borrow_mut();
        *output = bytes;
        output.as_ptr() as u32
    })
}

#[no_mangle]
pub extern "C" fn slides_output_length() -> u32 {
    OUTPUT.with(|slot| slot.borrow().len() as u32)
}
