use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub data_dir: Option<PathBuf>,
    pub start_minimized: bool,
    pub internal_webview_url: Option<String>,
    pub webview_title: Option<String>,
    pub harvest_cookies: bool,
    pub after_update: bool,
    pub wait_pid: Option<u32>,
}

impl CliArgs {
    pub fn parse_from_env() -> Self {
        Self::parse(std::env::args().skip(1))
    }

    pub fn parse<I, S>(iter: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut parsed = Self::default();
        let mut args = iter.into_iter();
        while let Some(arg) = args.next() {
            let token = arg.as_ref();
            if token == "--minimized" || token == "-m" {
                parsed.start_minimized = true;
            } else if token == "--harvest-cookies" {
                parsed.harvest_cookies = true;
            } else if token == "--after-update" {
                parsed.after_update = true;
            } else if token == "--wait-pid" {
                if let Some(next_val) = args.next() {
                    if let Ok(pid) = next_val.as_ref().trim().parse::<u32>() {
                        parsed.wait_pid = Some(pid);
                    }
                }
            } else if let Some(rest) = token.strip_prefix("--wait-pid=") {
                if let Ok(pid) = rest.trim().parse::<u32>() {
                    parsed.wait_pid = Some(pid);
                }
            } else if token == "--internal-webview" {
                if let Some(next_val) = args.next() {
                    let trimmed = next_val.as_ref().trim();
                    if !trimmed.is_empty() {
                        parsed.internal_webview_url = Some(trimmed.to_string());
                    }
                }
            } else if token == "--title" {
                if let Some(next_val) = args.next() {
                    parsed.webview_title = Some(next_val.as_ref().trim().to_string());
                }
            } else if token == "--data-dir" {
                if let Some(next_val) = args.next() {
                    let trimmed = next_val.as_ref().trim();
                    if !trimmed.is_empty() {
                        parsed.data_dir = Some(PathBuf::from(trimmed));
                    }
                }
            } else if let Some(rest) = token.strip_prefix("--data-dir=") {
                let trimmed = rest.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    parsed.data_dir = Some(PathBuf::from(trimmed));
                }
            }
        }
        parsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_data_dir_and_minimized_flags() {
        let cli = CliArgs::parse(["--data-dir", "D:\\PortableData", "-m", "--after-update", "--wait-pid", "4242"]);
        assert_eq!(cli.data_dir, Some(PathBuf::from("D:\\PortableData")));
        assert!(cli.start_minimized);
        assert!(cli.after_update);
        assert_eq!(cli.wait_pid, Some(4242));

        let cli_eq = CliArgs::parse(["--data-dir=C:\\TS\\UserData", "--minimized", "--wait-pid=9001"]);
        assert_eq!(cli_eq.data_dir, Some(PathBuf::from("C:\\TS\\UserData")));
        assert!(cli_eq.start_minimized);
        assert_eq!(cli_eq.wait_pid, Some(9001));
    }
}
