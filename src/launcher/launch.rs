use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::*,
};

/// What to hand to the shell: an app's user model id (`Package!App`, no path in it) is opened through the Apps folder.
pub fn shell_target(target: &str) -> String {
    let is_id = target.contains('!') && !target.contains(['\\', '/', ':']);
    if is_id { format!("shell:AppsFolder\\{target}") } else { target.to_string() }
}

/// Opens a web address with the shell, and leaves no trace in the recent launches.
pub fn open_url(url: &str) {
    if !cfg!(test) {
        let what = HSTRING::from(url);
        unsafe {
            ShellExecuteW(None, w!("open"), &what, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
}

/// Opens an app or file with the shell and remembers it as a recent launch. A target that no longer
/// exists just does nothing.
pub fn open(target: &str) {
    if !cfg!(test) {
        let what = HSTRING::from(shell_target(target));
        unsafe {
            ShellExecuteW(None, w!("open"), &what, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
    super::store::note_launched(target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aumid_becomes_apps_folder() {
        assert_eq!(shell_target("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
    }

    #[test]
    fn plain_path_unchanged() {
        assert_eq!(shell_target("C:\\Program Files\\Tool\\tool.exe"), "C:\\Program Files\\Tool\\tool.exe");
        assert_eq!(shell_target("C:\\Users\\a\\wow!.txt"), "C:\\Users\\a\\wow!.txt");
    }

    #[test]
    fn shell_prefix_unchanged() {
        assert_eq!(shell_target("shell:AppsFolder\\X!App"), "shell:AppsFolder\\X!App");
    }
}
