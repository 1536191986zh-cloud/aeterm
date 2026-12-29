use aeterm_core::BackdropMode;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tracing::warn;
use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
use windows_sys::Win32::UI::Controls::MARGINS;
use winit::window::Window;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

const DWMWCP_ROUND: i32 = 2;

const DWMSBT_NONE: i32 = 1;
const DWMSBT_MAINWINDOW: i32 = 2; // Mica
const DWMSBT_TRANSIENTWINDOW: i32 = 3; // Acrylic
const DWMSBT_TABBEDWINDOW: i32 = 4; // Mica Alt

/// Applies Windows 11 native DWM styling: dark mode, rounded corners, and Mica/Acrylic backdrop.
pub fn apply_win11_backdrop(window: &Window, backdrop: BackdropMode) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut std::ffi::c_void;

    unsafe {
        let dark_mode: i32 = 1;
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if hr != 0 {
            warn!(hr, "DWMWA_USE_IMMERSIVE_DARK_MODE failed");
        }

        let corner = DWMWCP_ROUND;
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if hr != 0 {
            warn!(hr, "DWMWA_WINDOW_CORNER_PREFERENCE failed");
        }

        let margins = match backdrop {
            BackdropMode::None => MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            },
            _ => MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        };
        let hr = DwmExtendFrameIntoClientArea(hwnd, &margins);
        if hr != 0 {
            warn!(hr, "DwmExtendFrameIntoClientArea failed");
        }

        let sbt = match backdrop {
            BackdropMode::None => DWMSBT_NONE,
            BackdropMode::Mica => DWMSBT_MAINWINDOW,
            BackdropMode::Acrylic => DWMSBT_TRANSIENTWINDOW,
            BackdropMode::MicaAlt => DWMSBT_TABBEDWINDOW,
        };
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &sbt as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if hr != 0 {
            warn!(hr, ?backdrop, "DWMWA_SYSTEMBACKDROP_TYPE failed");
        }
    }
}
