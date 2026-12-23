//! Generic multi-sort comparator for `ArgusTableRowData`.
//! Sorts rows according to active `SortKey` stack (supporting numbers, sizes, ratings, and strings).

use std::cmp::Ordering;
use torrserver_core::SortKey;
use torrserver_ui::slint::Model;
use torrserver_ui::ArgusTableRowData;

fn parse_size_heuristic(s: &str) -> u64 {
    let lower = s.to_lowercase();
    let num_str: String = lower
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect::<String>()
        .replace(',', ".");
    let val: f64 = num_str.parse().unwrap_or(0.0);
    if lower.contains("gb") || lower.contains("гб") {
        (val * 1024.0 * 1024.0 * 1024.0) as u64
    } else if lower.contains("mb") || lower.contains("мб") {
        (val * 1024.0 * 1024.0) as u64
    } else if lower.contains("kb") || lower.contains("кб") {
        (val * 1024.0) as u64
    } else {
        val as u64
    }
}

fn parse_u64_heuristic(s: &str) -> u64 {
    s.chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

fn parse_f32_heuristic(s: &str) -> f32 {
    s.replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .parse()
        .unwrap_or(0.0)
}

fn find_cell_text(row: &ArgusTableRowData, col_id: &str) -> String {
    for model in [&row.left_cells, &row.mid_cells, &row.right_cells] {
        for i in 0..model.row_count() {
            if let Some(c) = model.row_data(i) {
                if c.col_id.as_str() == col_id {
                    return c.text.to_string();
                }
            }
        }
    }
    String::new()
}

pub fn sort_argus_rows(rows: &mut [ArgusTableRowData], sort_stack: &[SortKey]) {
    if sort_stack.is_empty() {
        return;
    }
    rows.sort_by(|a, b| {
        for key in sort_stack {
            let col = key.col_id.as_str();
            let ord = match col {
                "title" => a.clean_title.as_str().cmp(b.clean_title.as_str()),
                "progress" => a.progress.partial_cmp(&b.progress).unwrap_or(Ordering::Equal),
                "seeds" | "peers" | "leechers" | "position" | "launch_count" | "files_count" => {
                    let va = parse_u64_heuristic(&find_cell_text(a, col));
                    let vb = parse_u64_heuristic(&find_cell_text(b, col));
                    va.cmp(&vb)
                }
                "size" | "dl_of_size" | "ram" => {
                    let va = parse_size_heuristic(&find_cell_text(a, col));
                    let vb = parse_size_heuristic(&find_cell_text(b, col));
                    va.cmp(&vb)
                }
                "kp" | "imdb" => {
                    let va = parse_f32_heuristic(&find_cell_text(a, col));
                    let vb = parse_f32_heuristic(&find_cell_text(b, col));
                    va.partial_cmp(&vb).unwrap_or(Ordering::Equal)
                }
                _ => {
                    let sa = find_cell_text(a, col);
                    let sb = find_cell_text(b, col);
                    sa.to_lowercase().cmp(&sb.to_lowercase())
                }
            };
            let ord = if key.desc { ord.reverse() } else { ord };
            if ord != Ordering::Equal {
                return ord;
            }
        }
        a.clean_title.as_str().cmp(b.clean_title.as_str())
    });

    for (idx, r) in rows.iter_mut().enumerate() {
        r.row_index = idx as i32;
    }
}
