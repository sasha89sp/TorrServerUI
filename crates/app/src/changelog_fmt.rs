//! Formats raw Markdown `CHANGELOG.md` into clean readable text for the About view.

/// Converts raw Markdown headings, bold/italic markers, inline code, links, and bullets
/// into crisp, human-readable text without leaking `#`, `**`, or backtick syntax into Slint.
pub fn format_changelog_for_ui(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_blank = true;

    for line in raw.lines() {
        let trimmed_end = line.trim_end();
        let trimmed = trimmed_end.trim_start();

        if trimmed.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("# ") {
            if !out.is_empty() && !prev_blank {
                out.push('\n');
            }
            out.push_str(&strip_inline_md(rest.trim()));
            out.push('\n');
            prev_blank = false;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("## ") {
            if !out.is_empty() && !prev_blank {
                out.push('\n');
            }
            let title = strip_inline_md(rest.trim())
                .replace('[', "")
                .replace(']', "");
            out.push_str("━━  ");
            out.push_str(&title);
            out.push_str("  ━━\n");
            prev_blank = false;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("### ") {
            if !prev_blank {
                out.push('\n');
            }
            out.push_str("▸ ");
            out.push_str(&strip_inline_md(rest.trim()));
            out.push('\n');
            prev_blank = false;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("#### ") {
            out.push_str("  ▪ ");
            out.push_str(&strip_inline_md(rest.trim()));
            out.push('\n');
            prev_blank = false;
            continue;
        }

        if trimmed.starts_with("---") || trimmed.starts_with("***") {
            out.push_str("────────────────────────\n");
            prev_blank = false;
            continue;
        }

        let leading_spaces = trimmed_end.len().saturating_sub(trimmed.len());
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if leading_spaces >= 2 {
                out.push_str("    ◦ ");
            } else {
                out.push_str("  • ");
            }
            out.push_str(&strip_inline_md(item.trim()));
            out.push('\n');
            prev_blank = false;
            continue;
        }

        out.push_str(&strip_inline_md(trimmed));
        out.push('\n');
        prev_blank = false;
    }

    out.trim().to_string()
}

fn strip_inline_md(input: &str) -> String {
    let mut s = strip_md_links(input);
    s = s.replace("**", "").replace("__", "").replace('`', "");
    s
}

fn strip_md_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']') {
                let end_br = i + 1 + close_br;
                if end_br + 1 < chars.len() && chars[end_br + 1] == '(' {
                    if let Some(close_par) = chars[end_br + 2..].iter().position(|&c| c == ')') {
                        let label: String = chars[i + 1..end_br].iter().collect();
                        out.push_str(&label);
                        i = end_br + 2 + close_par + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::format_changelog_for_ui;

    #[test]
    fn strips_raw_markdown_markers() {
        let md = "# Changelog\n\n## [v1.5.0] — 2026-12-19\n### Добавлено\n- **Новый** `плеер` ([ссылка](https://example.com))\n  - Вложенный пункт\n";
        let formatted = format_changelog_for_ui(md);
        assert!(formatted.contains("━━  v1.5.0 — 2026-12-19  ━━"));
        assert!(formatted.contains("▸ Добавлено"));
        assert!(formatted.contains("  • Новый плеер (ссылка)"));
        assert!(formatted.contains("    ◦ Вложенный пункт"));
        assert!(!formatted.contains("**"));
        assert!(!formatted.contains('`'));
    }
}
