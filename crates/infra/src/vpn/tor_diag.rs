//! Localized Russian diagnostics, status formatting, and bootstrap stage labels for the embedded Tor client.

use torrserver_core::TorSettings;

#[derive(Debug, Clone)]
pub struct TorRuntimeStatus {
    pub compiled_in: bool,
    pub enabled: bool,
    pub running: bool,
    pub bootstrapping: bool,
    pub bootstrap_pct: u8,
    pub bootstrap_stage: String,
    pub pt_installed: bool,
    pub circuit_epoch: u64,
    pub idle_secs: u64,
    pub socks5h_url: String,
    pub bridges_count: usize,
    pub status_note: String,
}

#[allow(clippy::too_many_arguments)]
pub fn format_tor_status_note(
    compiled_in: bool,
    cfg: &TorSettings,
    bootstrapping: bool,
    bootstrap_pct: u8,
    bootstrap_stage: &str,
    last_error: &str,
    running: bool,
    socks_port: u16,
    circuit_epoch: u64,
    bridges_count: usize,
) -> String {
    if !compiled_in {
        return "Бинарник tor не найден рядом с приложением или в UserData/tor/.".to_string();
    }
    if !cfg.enabled {
        return "Tor выключен в настройках".to_string();
    }
    if bootstrapping {
        return if bootstrap_stage.is_empty() {
            format!("Подключение Tor ({bootstrap_pct}%)...")
        } else {
            format!("{bootstrap_stage} ({bootstrap_pct}%)")
        };
    }
    if !last_error.is_empty() {
        return last_error.to_string();
    }
    if running {
        let epoch_tag = if circuit_epoch > 1 {
            format!(" • цепочка #{circuit_epoch}")
        } else {
            String::new()
        };
        return if bridges_count > 0 {
            format!("Tor активен • 127.0.0.1:{socks_port} ({bridges_count} мост.){epoch_tag}")
        } else {
            format!("Tor активен • 127.0.0.1:{socks_port}{epoch_tag}")
        };
    }
    if !bootstrap_stage.is_empty() {
        return bootstrap_stage.to_string();
    }
    "По требованию (запускается только при .onion или отказе AWG)".to_string()
}

/// Maps elapsed seconds during Tor bootstrap to a human-readable progress percent and stage label.
#[allow(dead_code)]
pub fn bootstrap_stage_for_elapsed(elapsed_secs: u64, has_bridges: bool) -> (u8, &'static str) {
    if elapsed_secs < 2 {
        (10, "Инициализация кэша UserData/tor/...")
    } else if elapsed_secs < 6 {
        if has_bridges {
            (25, "Запуск транспорта lyrebird и мостов...")
        } else {
            (25, "Подключение к каталогам Tor...")
        }
    } else if elapsed_secs < 14 {
        if has_bridges {
            (48, "Рукопожатие с мостом и загрузка консенсуса...")
        } else {
            (48, "Загрузка сетевого консенсуса...")
        }
    } else if elapsed_secs < 24 {
        (70, "Загрузка дескрипторов узлов...")
    } else if elapsed_secs < 34 {
        (85, "Построение зашифрованной цепочки (3 узла)...")
    } else {
        (92, "Ожидание подтверждения выходного узла...")
    }
}

/// Classifies an `arti-client` bootstrap error into a clear Russian reason and actionable fix.
pub fn classify_tor_error(raw_err: &str, has_bridges: bool, timeout_secs: u64) -> String {
    let low = raw_err.to_ascii_lowercase();
    if low.contains("timed out") || low.contains("timeout") {
        if has_bridges {
            return format!(
                "Таймаут через мост ({timeout_secs} с): мост может быть заблокирован или недоступен. Нажмите «Вставить и проверить мосты» для отсева мёртвых."
            );
        }
        return format!(
            "Таймаут подключения к Tor ({timeout_secs} с): провайдер блокирует прямые узлы Tor. Установите lyrebird и добавьте свежие мосты."
        );
    }
    if low.contains("connection refused") || low.contains("reset by peer") {
        if has_bridges {
            return "Соединение с мостом сброшено (Connection refused/reset). Попробуйте другой мост (WebTunnel или obfs4).".to_string();
        }
        return "Соединение с узлом Tor сброшено провайдером. Добавьте мосты obfs4 / WebTunnel.".to_string();
    }
    if low.contains("dns") || low.contains("failed to lookup") || low.contains("name resolution") {
        return "Ошибка DNS при поиске узла Tor. Проверьте интернет или укажите мост по прямому IP-адресу.".to_string();
    }
    if low.contains("lyrebird") || low.contains("transport") || low.contains("no such file") {
        return format!(
            "Не удалось запустить транспорт мостов (lyrebird): {raw_err}. Нажмите «Установить lyrebird»."
        );
    }
    if low.contains("clock") || low.contains("time skew") || low.contains("expired") {
        return "Сбой проверки времени/сертификата: проверьте системные дату, время и часовой пояс на устройстве.".to_string();
    }
    if has_bridges {
        format!("Ошибка Tor через мост: {raw_err}. Попробуйте проверить и заменить мосты.")
    } else {
        format!("Tor недоступен напрямую: {raw_err}. Установите lyrebird и добавьте мосты (obfs4/WebTunnel).")
    }
}
