//! Extended keyless Top collection feeds for the Movies "Альбомы / Топ" strip.
//! Uses real RuTor `/browse/` and `/search/` endpoints sorted by seeds descending.

use chrono::Datelike;
use reqwest::Client;
use serde_json::Value;
use torrserver_core::{parse_mirror_list, percent_encode_basic, DEFAULT_RUTOR_MIRRORS};

use crate::backend::search_rutor::{fetch_rutor_page, prioritize_mirrors, remember_mirror};

async fn fetch_rutor_paths(
    client: &Client,
    rutor_url: &str,
    tor_proxy: Option<&str>,
    paths: &[String],
) -> Result<(Vec<Value>, String), String> {
    let mirrors = prioritize_mirrors(parse_mirror_list(rutor_url, DEFAULT_RUTOR_MIRRORS));
    if mirrors.is_empty() {
        return Err("Список зеркал RuTor пуст".to_string());
    }
    let mut last_err = "Зеркала RuTor недоступны".to_string();
    for base in mirrors {
        let mut combined: Vec<Value> = Vec::new();
        let mut any_ok = false;
        for path in paths {
            let url = format!("{base}{path}");
            match fetch_rutor_page(client, tor_proxy, &base, &url).await {
                Ok(mut items) => {
                    any_ok = true;
                    combined.append(&mut items);
                }
                Err(err) => {
                    last_err = err;
                }
            }
        }
        if any_ok && !combined.is_empty() {
            remember_mirror(&base);
            return Ok((combined, base));
        }
    }
    Err(last_err)
}

fn filter_by_min_year(items: Vec<Value>, min_year: u16) -> Vec<Value> {
    items
        .into_iter()
        .filter(|v| {
            let y = v.get("year").and_then(Value::as_u64).unwrap_or(0) as u16;
            y == 0 || y >= min_year
        })
        .collect()
}

pub async fn fetch_rutor_top_collection(
    client: &Client,
    rutor_url: &str,
    tor_proxy: Option<&str>,
    period: &str,
) -> Result<(Vec<Value>, String), String> {
    let cur_year = chrono::Utc::now().year() as u16;
    let prev_year = cur_year.saturating_sub(1);
    let min_5y = cur_year.saturating_sub(5);

    match period {
        // RuTor browse/{page}/{category}/0/2 -> category 1 = Foreign movies, 4 = Series, 5 = Russian movies; sort 2 = seeds desc
        "top_all" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    "/browse/0/1/0/2".to_string(),
                    "/browse/1/1/0/2".to_string(),
                ],
            )
            .await
        }
        "top_5y" => {
            let (rows, mirror) = fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    format!("/search/0/1/100/2/{}", percent_encode_basic(&cur_year.to_string())),
                    format!("/search/0/1/100/2/{}", percent_encode_basic(&prev_year.to_string())),
                    format!(
                        "/search/0/1/100/2/{}",
                        percent_encode_basic(&cur_year.saturating_sub(2).to_string())
                    ),
                    "/browse/0/1/0/2".to_string(),
                ],
            )
            .await?;
            Ok((filter_by_min_year(rows, min_5y), mirror))
        }
        "year" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    format!("/search/0/1/100/2/{}", percent_encode_basic(&cur_year.to_string())),
                    format!("/search/0/1/100/2/{}", percent_encode_basic(&prev_year.to_string())),
                ],
            )
            .await
        }
        "month" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    "/browse/0/1/0/2".to_string(),
                    "/top".to_string(),
                ],
            )
            .await
        }
        "top_series" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    "/browse/0/4/0/2".to_string(),
                    "/browse/1/4/0/2".to_string(),
                ],
            )
            .await
        }
        "top_4k" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    format!("/search/0/1/100/2/{}", percent_encode_basic("2160p")),
                    format!("/search/0/4/100/2/{}", percent_encode_basic("2160p")),
                ],
            )
            .await
        }
        "top_ru" => {
            fetch_rutor_paths(
                client,
                rutor_url,
                tor_proxy,
                &[
                    "/browse/0/5/0/2".to_string(),
                    "/browse/1/5/0/2".to_string(),
                ],
            )
            .await
        }
        _ => {
            fetch_rutor_paths(client, rutor_url, tor_proxy, &["/top".to_string()]).await
        }
    }
}
