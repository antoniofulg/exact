//! Module export macro for native cdylib and standalone wasm Rust logic modules.

/// Export this app's data-only module as a native cdylib or standalone wasm.
/// `$new` constructs fresh state per session. Call only on the session's thread.
/// Input allocations must be freed by this module's deallocator, output is borrowed.
#[macro_export]
macro_rules! export {
    ($data:ty, $new:expr) => {
        $crate::export!(@exports $data, $new, false);
    };
    // Declares that all observable state lives in host inputs/Store/requests.
    // Construction, binding, activation and destruction must be effect-free;
    // parse must depend only on its explicit arguments/outcome. Derived caches
    // may be rebuilt. This is an author contract, not a proof by the runtime.
    ($data:ty, $new:expr, stateless) => {
        $crate::export!(@exports $data, $new, true);
    };
    (@exports $data:ty, $new:expr, $stateless:expr) => {
        #[no_mangle]
        pub extern "C" fn exact_logic_stateless() -> u32 {
            u32::from($stateless)
        }
        #[no_mangle]
        pub extern "C" fn exact_logic_abi() -> u32 {
            $crate::ABI
        }
        #[no_mangle]
        pub extern "C" fn exact_logic_create() -> usize {
            Box::into_raw(Box::new($crate::Session::<$data>::new($new))) as usize
        }
        #[no_mangle]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe extern "C" fn exact_logic_destroy(session: usize) {
            if session != 0 {
                drop(Box::from_raw(session as *mut $crate::Session<$data>));
            }
        }
        #[no_mangle]
        pub extern "C" fn exact_logic_alloc(len: u32) -> usize {
            if len as usize > $crate::MAX_MESSAGE {
                return 0;
            }
            Box::into_raw(vec![0u8; len as usize].into_boxed_slice()) as *mut u8 as usize
        }
        #[no_mangle]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe extern "C" fn exact_logic_dealloc(ptr: usize, len: u32) {
            if ptr != 0 {
                drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                    ptr as *mut u8,
                    len as usize,
                )));
            }
        }
        #[no_mangle]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe extern "C" fn exact_logic_call(session: usize, ptr: usize, len: u32) -> u32 {
            if session == 0 || ptr == 0 || len as usize > $crate::MAX_MESSAGE {
                return 1;
            }
            let input = std::slice::from_raw_parts(ptr as *const u8, len as usize);
            u32::from(
                (&mut *(session as *mut $crate::Session<$data>))
                    .dispatch(input)
                    .is_err(),
            )
        }
        #[no_mangle]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe extern "C" fn exact_logic_output(session: usize) -> usize {
            (&*(session as *const $crate::Session<$data>))
                .output()
                .as_ptr() as usize
        }
        #[no_mangle]
        #[allow(clippy::missing_safety_doc)]
        pub unsafe extern "C" fn exact_logic_output_len(session: usize) -> u32 {
            (&*(session as *const $crate::Session<$data>))
                .output()
                .len() as u32
        }
    };
}
