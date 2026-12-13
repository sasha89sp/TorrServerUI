use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub data_dir: Option<PathBuf>,
    pub start_minimized: bool,
    pub internal_webview_url: Option<String>,
    pub webview_title: Option<String>,
    pub harvest_cookies: bool,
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
        let cli = CliArgs::parse(["--data-dir", "D:\\PortableData", "-m"]);
        assert_eq!(cli.data_dir, Some(PathBuf::from("D:\\PortableData")));
        assert!(cli.start_minimized);

        let cli_eq = CliArgs::parse(["--data-dir=C:\\TS\\UserData", "--minimized"]);
        assert_eq!(cli_eq.data_dir, Some(PathBuf::from("C:\\TS\\UserData")));
        assert!(cli_eq.start_minimized);
    }
}
