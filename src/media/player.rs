use std::path::PathBuf;
use std::process::Command;

pub fn resolve_binary(name: &str, custom_path: Option<&str>) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(windows)]
            let sidecar = dir.join(format!("{}.exe", name));
            #[cfg(not(windows))]
            let sidecar = dir.join(name);
            if sidecar.is_file() {
                return sidecar;
            }
        }
    }

    if let Some(custom) = custom_path {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    PathBuf::from(name)
}

pub fn build_command(name: &str, custom_path: Option<&str>) -> Command {
    let bin = resolve_binary(name, custom_path);
    #[allow(unused_mut)]
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}
