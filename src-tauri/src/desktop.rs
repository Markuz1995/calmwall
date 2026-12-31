use crate::models::MonitorInfo;
use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;

#[cfg(windows)]
use windows::core::{w, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{GetStockObject, ScreenToClient, BLACK_BRUSH, HBRUSH};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetMessageW, PostMessageW, RegisterClassW, SendMessageTimeoutW, SetParent,
    SetWindowPos, TranslateMessage, HWND_BOTTOM, MSG, SMTO_NORMAL, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    WM_APP, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_VISIBLE,
};

const WM_DESTROY_HOSTS: u32 = WM_APP + 1;

/// Holds the native Windows child host HWNDs (one per monitor) that sit behind desktop icons.
pub struct DesktopHostManager {
    pub host_hwnds: HashMap<usize, isize>,
}

impl DesktopHostManager {
    pub fn new() -> Self {
        Self {
            host_hwnds: HashMap::new(),
        }
    }

    /// Creates (or recreates) one borderless child window per monitor anchored behind desktop icons.
    /// Compatible with Windows 11 24H2+ (Progman child below SHELLDLL_DefView) and Windows 10/11 23H2 (WorkerW).
    pub fn hosts_healthy(&self, monitors: &[MonitorInfo]) -> bool {
        #[cfg(windows)]
        {
            if self.host_hwnds.len() != monitors.len() || monitors.is_empty() {
                return false;
            }
            self.host_hwnds.values().all(|&h| unsafe {
                let hwnd = HWND(h as *mut _);
                windows::Win32::UI::WindowsAndMessaging::IsWindow(hwnd).as_bool()
                    && windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd)
                        .map(|p| !p.0.is_null())
                        .unwrap_or(false)
            })
        }
        #[cfg(not(windows))]
        {
            let _ = monitors;
            false
        }
    }

    pub fn ensure_hosts(&mut self, monitors: &[MonitorInfo]) -> Result<HashMap<usize, isize>, String> {
        #[cfg(windows)]
        {
            if self.hosts_healthy(monitors) {
                return Ok(self.host_hwnds.clone());
            }

            self.destroy_hosts();

            let monitors_owned = monitors.to_vec();
            let (tx, rx) = mpsc::channel::<Result<HashMap<usize, isize>, String>>();

            thread::spawn(move || {
                match create_hosts_on_thread(&monitors_owned) {
                    Ok(map) => {
                        let _ = tx.send(Ok(map));
                        // Message pump keeps host windows responsive to Windows shell redraws
                        unsafe {
                            let mut msg = MSG::default();
                            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                                if msg.message == WM_DESTROY_HOSTS {
                                    break;
                                }
                                let _ = TranslateMessage(&msg);
                                DispatchMessageW(&msg);
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                    }
                }
            });

            let map = rx
                .recv()
                .map_err(|e| format!("Host thread channel error: {e}"))??;
            self.host_hwnds = map.clone();
            Ok(map)
        }

        #[cfg(not(windows))]
        {
            let _ = monitors;
            Err("Desktop host is only supported on Windows".to_string())
        }
    }

    pub fn destroy_hosts(&mut self) {
        #[cfg(windows)]
        {
            for (_, hwnd_val) in self.host_hwnds.drain() {
                unsafe {
                    let hwnd = HWND(hwnd_val as *mut _);
                    let _ = PostMessageW(hwnd, WM_DESTROY_HOSTS, WPARAM(0), LPARAM(0));
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }
}

impl Drop for DesktopHostManager {
    fn drop(&mut self) {
        self.destroy_hosts();
    }
}

#[cfg(windows)]
struct DesktopLayerTarget {
    parent: HWND,
    insert_after: HWND,
}

#[cfg(windows)]
unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn resolve_desktop_layer() -> Result<DesktopLayerTarget, String> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null())
            .map_err(|e| format!("No se encontró la ventana Progman: {e}"))?;

        // Trigger Windows to create/refresh the desktop WorkerW layer
        let mut _result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(0x1),
            SMTO_NORMAL,
            1000,
            Some(&mut _result),
        );
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            1000,
            Some(&mut _result),
        );

        // Windows 11 24H2+: SHELLDLL_DefView is often a direct child of Progman,
        // and custom wallpaper windows must be children of Progman placed right below SHELLDLL_DefView.
        if let Ok(def_view) = FindWindowExW(progman, HWND::default(), w!("SHELLDLL_DefView"), PCWSTR::null()) {
            if !def_view.0.is_null() {
                return Ok(DesktopLayerTarget {
                    parent: progman,
                    insert_after: def_view,
                });
            }
        }

        // Classic Windows 10 / 11 23H2 path: find WorkerW sibling after the WorkerW containing SHELLDLL_DefView
        struct EnumData {
            workerw: HWND,
        }
        let mut data = EnumData {
            workerw: HWND::default(),
        };

        unsafe extern "system" fn enum_cb(top_handle: HWND, lparam: LPARAM) -> BOOL {
            let data = &mut *(lparam.0 as *mut EnumData);
            if let Ok(shell_view) =
                FindWindowExW(top_handle, HWND::default(), w!("SHELLDLL_DefView"), PCWSTR::null())
            {
                if !shell_view.0.is_null() {
                    if let Ok(worker) = FindWindowExW(
                        HWND::default(),
                        top_handle,
                        w!("WorkerW"),
                        PCWSTR::null(),
                    ) {
                        if !worker.0.is_null() {
                            data.workerw = worker;
                            return BOOL(0);
                        }
                    }
                }
            }
            BOOL(1)
        }

        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut data as *mut _ as isize));

        if !data.workerw.0.is_null() {
            return Ok(DesktopLayerTarget {
                parent: data.workerw,
                insert_after: HWND_BOTTOM,
            });
        }

        // Fallback: attach directly to Progman at bottom
        Ok(DesktopLayerTarget {
            parent: progman,
            insert_after: HWND_BOTTOM,
        })
    }
}

#[cfg(windows)]
fn create_hosts_on_thread(monitors: &[MonitorInfo]) -> Result<HashMap<usize, isize>, String> {
    let target = resolve_desktop_layer()?;

    unsafe {
        let hinstance = GetModuleHandleW(PCWSTR::null())
            .map_err(|e| format!("GetModuleHandleW falló: {e}"))?;
        let class_name = w!("CalmWallHostClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(host_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let mut map = HashMap::new();

        for mon in monitors {
            // Convert virtual desktop coordinates (can be negative on left monitors!) to parent client space
            let mut pt = POINT { x: mon.x, y: mon.y };
            let _ = ScreenToClient(target.parent, &mut pt);

            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class_name,
                w!("CalmWallHost"),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                pt.x,
                pt.y,
                mon.width,
                mon.height,
                target.parent,
                None,
                hinstance,
                None,
            )
            .map_err(|e| format!("CreateWindowExW falló para monitor {}: {e}", mon.index))?;

            let _ = SetParent(hwnd, target.parent);
            let _ = SetWindowPos(
                hwnd,
                target.insert_after,
                pt.x,
                pt.y,
                mon.width,
                mon.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );

            map.insert(mon.index, hwnd.0 as isize);
        }

        Ok(map)
    }
}
