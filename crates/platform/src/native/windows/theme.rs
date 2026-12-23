//! Dark or light, as the user chose for apps in the settings of Windows.

use vd_contracts::AppTheme;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

use crate::{Result, SystemTheme};

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsTheme;

impl SystemTheme for WindowsTheme {
    fn theme(&self) -> Result<AppTheme> {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let (mut value, mut size) = (0u32, 4u32);
        // SAFETY: `value` is as large as `size` says, and only a number of that size is asked for
        let status = unsafe {
            let data = (&raw mut value).cast();
            RegGetValueW(
                HKEY_CURRENT_USER,
                key,
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(data),
                Some(&raw mut size),
            )
        };
        // Windows is light until the user has chosen
        Ok(if status == ERROR_SUCCESS && value == 0 { AppTheme::Dark } else { AppTheme::Light })
    }
}
