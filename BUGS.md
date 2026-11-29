# BUGS.md — Известные баги и ограничения ОС

## Ограничения среды сборки
1. **Сборка Rust в Google AI Studio Build:** в облачном контейнере AI Studio не установлен toolchain `rustc`/`cargo`; проверка компиляции, unit-тесты `cargo test` и сборка портативного `TorrServerUI.exe` выполняются в GitHub Actions (`.github/workflows/build-windows.yml`, runner `windows-latest`).

## Известные ограничения Windows и платформ
- **Read-Only каталоги (`Program Files`, защищённые флешки):** при отсутствии прав записи в `UserData/` приложение автоматически переходит в режим «только чтение» (SQLite открывается с `?immutable=1`, сохранение настроек, `secrets.enc`, бэкапов и запись логов на диск безопасно отключаются).
- **Системный акцент Windows (`AccentColor`):** в реестре `HKCU\Software\Microsoft\Windows\DWM\AccentColor` цвет хранится в формате `ABGR` (`0xAABBGGRR`), поэтому при чтении выполняется конвертация в RGB `#RRGGBB`.
- **Портативность `UserData/secrets.enc` в режиме DPAPI:** при переносе папки `UserData/` на другой ПК Windows ключи, зашифрованные через Windows DPAPI, привязаны к текущему профилю пользователя ОС. Для переносной флешки между разными ПК необходимо переключить `SecretStore` на кроссплатформенный режим «Мастер-пароль (Argon2 + ChaCha20-Poly1305)».
- **Изолированное окно RuTracker WebView2:** требует установленного системного компонента Microsoft Edge WebView2 Runtime (предустановлен в Windows 11 и большинстве сборок Windows 10). При его отсутствии ручной ввод Cookie и HTTP/SOCKS5-поиск продолжают работать штатно.
