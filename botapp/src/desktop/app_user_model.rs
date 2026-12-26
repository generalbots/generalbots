//! Per-window Windows AppUserModelID for Desktop Edition (#4179).
//!
//! `desktop/windows/install-desktop.ps1` stamps each shortcut with
//! `org.generalbots.desktop.app.<id>` (or `org.generalbots.desktop.Launcher`).
//! The shared host must give every native window the same identity so taskbar
//! grouping, pinning and shortcut relaunch match the installed entry instead
//! of collapsing all apps under one icon.

/// Stable identity for the launcher and host-level windows.
pub const LAUNCHER_APP_ID: &str = "org.generalbots.desktop.Launcher";

/// Pure mapping from a native window label to its Windows AppUserModelID.
/// `gb-app-<id>` windows get their catalog app identity; launcher and settings
/// belong to the General Bots launcher group.
pub fn app_user_model_id_for_label(label: &str) -> String {
    if let Some(app_id) = label.strip_prefix("gb-app-") {
        if !app_id.is_empty()
            && app_id.len() <= 64
            && app_id
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        {
            return format!("org.generalbots.desktop.app.{app_id}");
        }
    }
    LAUNCHER_APP_ID.to_string()
}

/// Sets the process-level fallback identity before any window is created.
pub fn initialize_process() {
    #[cfg(target_os = "windows")]
    {
        platform::set_process_app_id(LAUNCHER_APP_ID);
    }
}

/// Applies the window-specific identity after a window exists. On Unix the
/// matching identity is provided by the desktop entry startup class instead.
pub fn apply_to_window(window: &tauri::WebviewWindow, label: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let app_id = app_user_model_id_for_label(label);
        platform::set_window_app_id(window, &app_id)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, label);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tauri::WebviewWindow;

    type Hresult = i32;
    const S_OK: i32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    struct PropVariant {
        vt: u16,
        reserved: [u16; 3],
        data: [u64; 2],
    }

    #[repr(C)]
    struct PropertyStoreVtbl {
        slots: [usize; 8],
    }

    #[repr(C)]
    struct PropertyStore {
        vtbl: *const PropertyStoreVtbl,
    }

    const VT_LPWSTR: u16 = 31;
    const IID_IPROPERTY_STORE: Guid = Guid {
        data1: 0x886d8eeb,
        data2: 0x8cf2,
        data3: 0x4446,
        data4: [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99],
    };
    const PKEY_APP_USER_MODEL_ID: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0x9f4c2855,
            data2: 0x9f79,
            data3: 0x4b39,
            data4: [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3],
        },
        pid: 5,
    };

    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> Hresult;
        fn SHGetPropertyStoreForWindow(
            hwnd: *mut core::ffi::c_void,
            riid: *const Guid,
            out: *mut *mut core::ffi::c_void,
        ) -> Hresult;
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn set_process_app_id(app_id: &str) {
        let text = wide(app_id);
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(text.as_ptr());
        }
    }

    pub(super) fn set_window_app_id(
        window: &WebviewWindow,
        app_id: &str,
    ) -> Result<(), String> {
        let handle = window
            .window_handle()
            .map_err(|error| format!("window handle unavailable: {error}"))?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return Err("window is not a Win32 window".to_string());
        };
        let hwnd = win32.hwnd.as_ptr();
        let text = wide(app_id);
        let mut raw_store: *mut core::ffi::c_void = std::ptr::null_mut();
        let init = unsafe {
            SHGetPropertyStoreForWindow(
                hwnd,
                &IID_IPROPERTY_STORE as *const Guid,
                &mut raw_store,
            )
        };
        if init != S_OK || raw_store.is_null() {
            return Err(format!("could not open the window property store (0x{init:08x})"));
        }
        let store = raw_store as *mut PropertyStore;
        let result = unsafe {
            type SetValue = unsafe extern "system" fn(
                *mut core::ffi::c_void,
                *const PropertyKey,
                *const PropVariant,
            ) -> Hresult;
            type Commit = unsafe extern "system" fn(*mut core::ffi::c_void) -> Hresult;
            type Release = unsafe extern "system" fn(*mut core::ffi::c_void) -> u32;
            let vtbl = &*(*store).vtbl;
            let set_value: Option<SetValue> = std::mem::transmute(vtbl.slots[6]);
            let commit: Option<Commit> = std::mem::transmute(vtbl.slots[7]);
            let release: Option<Release> = std::mem::transmute(vtbl.slots[2]);
            let value = PropVariant {
                vt: VT_LPWSTR,
                reserved: [0; 3],
                data: [text.as_ptr() as usize as u64, 0],
            };
            let outcome = match (set_value, commit) {
                (Some(set_value), Some(commit)) => {
                    let set_result =
                        set_value(raw_store, &PKEY_APP_USER_MODEL_ID, &value);
                    if set_result == S_OK {
                        commit(raw_store)
                    } else {
                        set_result
                    }
                }
                _ => -1,
            };
            if let Some(release) = release {
                release(raw_store);
            }
            outcome
        };
        if result == S_OK {
            Ok(())
        } else {
            Err(format!("could not set the window AppUserModelID (0x{result:08x})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_identity_matches_installer_shortcut_app_ids() {
        assert_eq!(
            app_user_model_id_for_label("gb-app-sheet"),
            "org.generalbots.desktop.app.sheet"
        );
        assert_eq!(
            app_user_model_id_for_label("gb-app-docs"),
            "org.generalbots.desktop.app.docs"
        );
        assert_eq!(
            app_user_model_id_for_label("gb-launcher"),
            "org.generalbots.desktop.Launcher"
        );
        assert_eq!(
            app_user_model_id_for_label("gb-settings"),
            "org.generalbots.desktop.Launcher"
        );
        assert_eq!(
            app_user_model_id_for_label("gb-app-../../evil"),
            "org.generalbots.desktop.Launcher"
        );
        assert_eq!(
            app_user_model_id_for_label("main"),
            "org.generalbots.desktop.Launcher"
        );
    }
}
