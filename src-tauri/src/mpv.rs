use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct MpvInstance {
    pub child: Child,
    pub pipe_name: String,
    pub video_path: String,
    pub is_playlist: bool,
    pub is_paused: bool,
}

pub struct MpvManager {
    instances: HashMap<usize, MpvInstance>,
    #[cfg(windows)]
    job_handle: Option<isize>,
}

impl MpvManager {
    pub fn new() -> Self {
        #[cfg(windows)]
        let job_handle = create_kill_on_close_job();

        Self {
            instances: HashMap::new(),
            #[cfg(windows)]
            job_handle,
        }
    }

    pub fn find_mpv_executable(custom_path: Option<&str>) -> Option<PathBuf> {
        if let Some(p) = custom_path {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }

        // Check next to our own executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let bundled = dir.join("mpv.exe");
                if bundled.is_file() {
                    return Some(bundled);
                }
            }
        }

        // Common Windows install locations
        let candidates = [
            r"C:\Program Files\MPV Player\mpv.exe",
            r"C:\Program Files\mpv\mpv.exe",
            r"C:\Program Files (x86)\MPV Player\mpv.exe",
            r"C:\Program Files\Lively Wallpaper\Plugins\Mpv\mpv.exe",
        ];
        for c in candidates {
            let pb = PathBuf::from(c);
            if pb.is_file() {
                return Some(pb);
            }
        }

        // Check PATH
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join("mpv.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        None
    }

    pub fn play_on_monitor(
        &mut self,
        monitor_index: usize,
        host_hwnd: isize,
        mpv_exe: &Path,
        video_path: &str,
        is_playlist: bool,
        smooth_fade_script: Option<&Path>,
        eco_fps_cap: u32,
        muted: bool,
        volume: u32,
        speed: f32,
    ) -> Result<(), String> {
        // If mpv is already running in single-video mode, try fast IPC loadfile
        if !is_playlist {
            if let Some(inst) = self.instances.get_mut(&monitor_index) {
                if !inst.is_playlist && inst.child.try_wait().ok().flatten().is_none() {
                    if inst.video_path == video_path {
                        let _ = send_ipc(
                            &inst.pipe_name,
                            r#"{"command":["set_property","pause",false]}"#,
                        );
                        inst.is_paused = false;
                        return Ok(());
                    }
                    let escaped = serde_json::to_string(video_path).unwrap_or_default();
                    let cmd = format!(r#"{{"command":["loadfile",{escaped},"replace"]}}"#);
                    if send_ipc(&inst.pipe_name, &cmd).is_ok() {
                        let _ = send_ipc(
                            &inst.pipe_name,
                            r#"{"command":["set_property","pause",false]}"#,
                        );
                        inst.video_path = video_path.to_string();
                        inst.is_paused = false;
                        return Ok(());
                    }
                }
            }
        }

        // Otherwise stop old instance and spawn a clean hardware-accelerated mpv
        self.stop_monitor(monitor_index);

        let pipe_name = format!(r"\\.\pipe\calmwall-mpv-{monitor_index}");

        let mut cmd = Command::new(mpv_exe);
        cmd.arg("--no-config")
            .arg("--profile=fast")
            .arg(format!("--wid={host_hwnd}"))
            .arg("--hwdec=d3d11va")
            .arg("--vo=gpu")
            .arg("--gpu-context=d3d11")
            .arg("--cache=no")
            .arg("--demuxer-max-bytes=16MiB")
            .arg("--demuxer-max-back-bytes=8MiB")
            .arg("--no-osc")
            .arg("--no-osd-bar")
            .arg("--no-input-default-bindings")
            .arg("--no-terminal")
            .arg("--keep-open=yes")
            .arg("--panscan=1.0")
            .arg("--background-color=#000000")
            .arg(format!("--speed={:.2}", speed.clamp(0.25, 2.0)))
            .arg(format!("--input-ipc-server={pipe_name}"));

        if let Some(script_path) = smooth_fade_script {
            cmd.arg("--brightness=-100")
                .arg(format!("--script={}", script_path.display()));
        }

        if muted || volume == 0 {
            cmd.arg("--no-audio");
        } else {
            cmd.arg(format!("--volume={}", volume.min(100)));
        }

        // Keep zero-copy GPU decoding (avoid CPU lavfi fps filter on videos)
        let _ = eco_fps_cap;

        if is_playlist {
            cmd.arg("--image-display-duration=25")
                .arg("--shuffle")
                .arg("--loop-playlist=inf")
                .arg(format!("--playlist={video_path}"));
        } else {
            cmd.arg("--image-display-duration=inf")
                .arg("--loop-file=inf")
                .arg(video_path);
        }

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar mpv para monitor {monitor_index}: {e}"))?;

        #[cfg(windows)]
        if let Some(job) = self.job_handle {
            unsafe {
                let proc_handle = HANDLE(child.as_raw_handle() as *mut _);
                let _ = AssignProcessToJobObject(HANDLE(job as *mut _), proc_handle);
            }
        }

        self.instances.insert(
            monitor_index,
            MpvInstance {
                child,
                pipe_name,
                video_path: video_path.to_string(),
                is_playlist,
                is_paused: false,
            },
        );

        Ok(())
    }

    pub fn set_paused(&mut self, monitor_index: usize, paused: bool) {
        if let Some(inst) = self.instances.get_mut(&monitor_index) {
            if inst.is_paused == paused {
                return;
            }
            let val = if paused { "true" } else { "false" };
            let cmd = format!(r#"{{"command":["set_property","pause",{val}]}}"#);
            if send_ipc(&inst.pipe_name, &cmd).is_ok() {
                inst.is_paused = paused;
            }
        }
    }

    pub fn is_alive(&mut self, monitor_index: usize) -> bool {
        if let Some(inst) = self.instances.get_mut(&monitor_index) {
            inst.child.try_wait().ok().flatten().is_none()
        } else {
            false
        }
    }

    pub fn is_playing(&self, monitor_index: usize) -> bool {
        self.instances
            .get(&monitor_index)
            .map(|i| !i.is_paused)
            .unwrap_or(false)
    }

    pub fn update_playback_props(&mut self, muted: bool, volume: u32, speed: f32) {
        for inst in self.instances.values() {
            let mute_str = if muted || volume == 0 { "true" } else { "false" };
            let _ = send_ipc(
                &inst.pipe_name,
                &format!(r#"{{"command":["set_property","mute",{mute_str}]}}"#),
            );
            let _ = send_ipc(
                &inst.pipe_name,
                &format!(r#"{{"command":["set_property","volume",{}]}}"#, volume.min(100)),
            );
            let _ = send_ipc(
                &inst.pipe_name,
                &format!(r#"{{"command":["set_property","speed",{:.2}]}}"#, speed.clamp(0.25, 2.0)),
            );
        }
    }

    pub fn stop_monitor(&mut self, monitor_index: usize) {
        if let Some(mut inst) = self.instances.remove(&monitor_index) {
            let _ = send_ipc(&inst.pipe_name, r#"{"command":["quit"]}"#);
            let _ = inst.child.kill();
            let _ = inst.child.wait();
        }
    }

    pub fn stop_all(&mut self) {
        let keys: Vec<usize> = self.instances.keys().copied().collect();
        for k in keys {
            self.stop_monitor(k);
        }
    }
}

impl Drop for MpvManager {
    fn drop(&mut self) {
        self.stop_all();
        #[cfg(windows)]
        if let Some(job) = self.job_handle.take() {
            unsafe {
                let _ = CloseHandle(HANDLE(job as *mut _));
            }
        }
    }
}

fn send_ipc(pipe_name: &str, json_line: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).open(pipe_name)?;
    file.write_all(json_line.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()
}

#[cfg(windows)]
fn create_kill_on_close_job() -> Option<isize> {
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .is_ok();
        if ok {
            Some(job.0 as isize)
        } else {
            let _ = CloseHandle(job);
            None
        }
    }
}
