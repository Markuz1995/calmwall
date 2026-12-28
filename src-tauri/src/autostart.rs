#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status.is_err() {
            return Err(format!("No se pudo abrir la clave Run del registro: {status:?}"));
        }

        let res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("No se pudo obtener la ruta del ejecutable: {e}"))?;
            let value = format!("\"{}\" --minimized", exe.display());
            let mut wide: Vec<u16> = value.encode_utf16().collect();
            wide.push(0);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, w!("CalmWall"), 0, REG_SZ, Some(bytes))
        } else {
            let _ = RegDeleteValueW(hkey, w!("CalmWall"));
            windows::Win32::Foundation::ERROR_SUCCESS
        };

        let _ = RegCloseKey(hkey);

        if res.is_err() {
            return Err(format!("Error actualizando inicio con Windows: {res:?}"));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}
