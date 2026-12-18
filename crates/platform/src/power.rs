use torrserver_core::PowerAction;

/// Returns whether the current OS supports host sleep / shutdown commands.
pub fn supports_os_power_actions() -> bool {
    !cfg!(target_os = "android")
}

/// Executes a host OS power action (Windows / macOS / Linux).
/// `PowerAction::StopAndPause` is handled inside the application controller.
pub fn execute_power_action(action: PowerAction) -> Result<(), String> {
    if action == PowerAction::StopAndPause {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let status = match action {
            PowerAction::Shutdown => Command::new("shutdown")
                .args(["/s", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .status(),
            PowerAction::Sleep => Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .creation_flags(CREATE_NO_WINDOW)
                .status(),
            PowerAction::StopAndPause => unreachable!(),
        };
        status
            .map_err(|e| format!("Не удалось выполнить действие питания Windows: {e}"))
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(format!("Команда питания завершилась с кодом {:?}", s.code()))
                }
            })
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        let status = match action {
            PowerAction::Sleep => Command::new("pmset").args(["sleepnow"]).status(),
            PowerAction::Shutdown => Command::new("osascript")
                .args(["-e", "tell app \"System Events\" to shut down"])
                .status(),
            PowerAction::StopAndPause => unreachable!(),
        };
        status
            .map_err(|e| format!("Не удалось выполнить действие питания macOS: {e}"))
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(format!("Команда питания macOS завершилась с кодом {:?}", s.code()))
                }
            })
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        use std::process::Command;
        let arg = match action {
            PowerAction::Sleep => "suspend",
            PowerAction::Shutdown => "poweroff",
            PowerAction::StopAndPause => unreachable!(),
        };
        Command::new("systemctl")
            .arg(arg)
            .status()
            .map_err(|e| format!("Не удалось выполнить systemctl {arg}: {e}"))
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(format!("systemctl {arg} завершился с кодом {:?}", s.code()))
                }
            })
    }

    #[cfg(target_os = "android")]
    {
        let _ = action;
        Ok(())
    }
}
