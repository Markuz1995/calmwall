use crate::models::MonitorInfo;

#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible,
    IsZoomed, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    #[cfg(windows)]
    {
        let mut monitors: Vec<MonitorInfo> = Vec::new();

        unsafe extern "system" fn callback(
            hmonitor: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;

            if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _).as_bool() {
                let rc = info.monitorInfo.rcMonitor;
                let work = info.monitorInfo.rcWork;
                let is_primary = (info.monitorInfo.dwFlags & 1) != 0;
                let raw_name = String::from_utf16_lossy(&info.szDevice);
                let clean_name = raw_name.trim_end_matches('\0').to_string();

                let index = list.len();
                list.push(MonitorInfo {
                    index,
                    name: if clean_name.is_empty() {
                        format!("Monitor {}", index + 1)
                    } else {
                        clean_name
                    },
                    x: rc.left,
                    y: rc.top,
                    width: rc.right - rc.left,
                    height: rc.bottom - rc.top,
                    work_x: work.left,
                    work_y: work.top,
                    work_width: work.right - work.left,
                    work_height: work.bottom - work.top,
                    is_primary,
                });
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(callback),
                LPARAM(&mut monitors as *mut _ as isize),
            );
        }

        // Sort primary first, then left-to-right so Monitor 1/2 ordering is intuitive
        monitors.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then_with(|| a.x.cmp(&b.x))
                .then_with(|| a.y.cmp(&b.y))
        });
        for (i, m) in monitors.iter_mut().enumerate() {
            m.index = i;
        }
        monitors
    }

    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Checks each monitor independently to determine whether it is covered by a maximized
/// or fullscreen application window.
/// If Monitor 1 has a maximized app, only Monitor 1 returns `true` while Monitor 2 returns `false`!
pub fn detect_covered_monitors(monitors: &[MonitorInfo]) -> Vec<bool> {
    let mut covered = vec![false; monitors.len()];
    if monitors.is_empty() {
        return covered;
    }

    #[cfg(windows)]
    {
        struct State<'a> {
            monitors: &'a [MonitorInfo],
            covered: &'a mut [bool],
        }

        let mut state = State {
            monitors,
            covered: &mut covered,
        };

        unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = &mut *(lparam.0 as *mut State);

            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }

            // Skip tool windows (overlays, widgets, popups)
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                return BOOL(1);
            }

            // Skip UWP cloaked (background/virtual desktop) windows
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut _ as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return BOOL(1);
            }

            // Skip desktop shell & CalmWall host windows
            let mut class_buf = [0u16; 128];
            let len = GetClassNameW(hwnd, &mut class_buf);
            if len > 0 {
                let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
                if matches!(
                    class_name.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "CalmWallHostClass"
                        | "Windows.UI.Core.CoreWindow"
                        | "ApplicationFrameWindow"
                ) && class_name != "ApplicationFrameWindow"
                {
                    return BOOL(1);
                }
            }

            // Get accurate visible window bounds
            let mut rect = RECT::default();
            let got_dwm = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut rect as *mut _ as *mut _,
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok();
            if !got_dwm && GetWindowRect(hwnd, &mut rect).is_err() {
                return BOOL(1);
            }

            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w <= 100 || h <= 100 {
                return BOOL(1);
            }

            let is_zoomed = IsZoomed(hwnd).as_bool();

            for (idx, mon) in state.monitors.iter().enumerate() {
                if state.covered[idx] {
                    continue;
                }

                let m_left = mon.work_x;
                let m_top = mon.work_y;
                let m_right = mon.work_x + mon.work_width;
                let m_bottom = mon.work_y + mon.work_height;

                let inter_w = (rect.right.min(m_right) - rect.left.max(m_left)).max(0) as i64;
                let inter_h = (rect.bottom.min(m_bottom) - rect.top.max(m_top)).max(0) as i64;
                let inter_area = inter_w * inter_h;
                let work_area = (mon.work_width.max(1) as i64) * (mon.work_height.max(1) as i64);

                let coverage = (inter_area as f64) / (work_area as f64);

                // Consider monitor covered if window is maximized on it or covers >= 92% of work area
                if (is_zoomed && coverage >= 0.85) || coverage >= 0.92 {
                    state.covered[idx] = true;
                }
            }

            // Early exit if all monitors are already detected as covered
            if state.covered.iter().all(|&c| c) {
                return BOOL(0);
            }
            BOOL(1)
        }

        unsafe {
            let _ = EnumWindows(Some(enum_win_cb), LPARAM(&mut state as *mut _ as isize));
        }
    }

    covered
}
