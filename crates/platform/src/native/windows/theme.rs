//! Dark or light, and animations on or off, as the user chose in the settings of Windows.

use vd_contracts::AppTheme;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, w};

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

    fn is_motion_reduced(&self) -> Result<bool> {
        let mut is_animated = BOOL(1);
        // SAFETY: this question writes one BOOL, which outlives the call
        let asked = unsafe {
            let answer = (&raw mut is_animated).cast();
            let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(answer), flags)
        };
        // Windows animates unless it says otherwise
        Ok(asked.is_ok() && !is_animated.as_bool())
    }
}
