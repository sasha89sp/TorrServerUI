import React, { useEffect, useState } from 'react';
import { modulesBridge } from '../../api/modulesBridge';
import { tauriBridge } from '../../api/tauriBridge';
import {
  DEFAULT_SEARCH_SETTINGS,
  JACRED_MIRROR_PRESETS,
  type JacRedProbeResult,
  type SearchSecretsStatus,
  type SearchSettingsConfig,
} from '../../types/modules234';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton, UiSelect, UiSwitch } from '../primitives/UiControl';
import { UiSettingsRow } from '../primitives/UiSettingsRow';
import {
  clearSearchHistory,
  DEFAULT_SEARCH_HISTORY_LIMIT,
  getSearchHistoryLimit,
  getTotalSearchHistoryCount,
  isSearchHistoryEnabled,
  SEARCH_HISTORY_EVENT,
  setSearchHistoryEnabled,
  setSearchHistoryLimit,
} from '../../utils/searchHistoryStore';

interface SearchSettingsPanelProps {
  onToast: (msg: string) => void;
}

const ONION_RUTRACKER = 'http://rutrackerripnext.onion';

export const SearchSettingsPanel: React.FC<SearchSettingsPanelProps> = ({ onToast }) => {
  const [cfg, setCfg] = useState<SearchSettingsConfig>(DEFAULT_SEARCH_SETTINGS);
  const [secrets, setSecrets] = useState<SearchSecretsStatus>({
    has_jacred_api_key: false,
    has_rutracker_cookie: false,
    jacred_masked: '',
    cookie_masked: '',
  });
  const [jacredKeyInput, setJacredKeyInput] = useState('');
  const [cookieInput, setCookieInput] = useState('');
  const [testing, setTesting] = useState(false);
  const [probe, setProbe] = useState<JacRedProbeResult | null>(null);
  const [saveHist, setSaveHist] = useState(() => isSearchHistoryEnabled());
  const [histCount, setHistCount] = useState(() => getTotalSearchHistoryCount());
  const [histLimit, setHistLimit] = useState(() => String(getSearchHistoryLimit()));

  useEffect(() => {
    const sync = () => {
      setSaveHist(isSearchHistoryEnabled());
      setHistCount(getTotalSearchHistoryCount());
      setHistLimit(String(getSearchHistoryLimit()));
    };
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, []);

  useEffect(() => {
    let active = true;
    void Promise.all([
      modulesBridge.loadSearch(),
      modulesBridge.getSearchSecretsStatus(),
    ]).then(([c, s]) => {
      if (!active) return;
      setCfg(c);
      setSecrets(s);
    });
    return () => {
      active = false;
    };
  }, []);

  const patch = <K extends keyof SearchSettingsConfig>(key: K, val: SearchSettingsConfig[K]) => {
    const next = { ...cfg, [key]: val };
    setCfg(next);
    window.dispatchEvent(new CustomEvent('asrx:search-settings-changed', { detail: next }));
    void modulesBridge.saveSearch(next);
  };

  const presetValue = JACRED_MIRROR_PRESETS.some((p) => p.value === cfg.jacred_url)
    ? cfg.jacred_url
    : 'auto';

  const handleTest = async () => {
    setTesting(true);
    try {
      const res = await modulesBridge.testJacRed(cfg.jacred_url, jacredKeyInput);
      setProbe(res);
      onToast(res.message);
    } finally {
      setTesting(false);
    }
  };

  const handleAddOnion = () => {
    if (cfg.rutracker_url.includes('.onion')) {
      onToast('Зеркало .onion уже добавлено');
      return;
    }
    const nextUrl = cfg.rutracker_url.trim()
      ? `${cfg.rutracker_url.trim()}, ${ONION_RUTRACKER}`
      : ONION_RUTRACKER;
    patch('rutracker_url', nextUrl);
    onToast('Добавлено зеркало .onion (автомаршрутизация через Tor)');
  };

  const handleSaveSecrets = async () => {
    const next = await modulesBridge.saveSearchSecrets(jacredKeyInput, cookieInput);
    setSecrets(next);
    setJacredKeyInput('');
    setCookieInput('');
    onToast('Ключ JacRed и Cookie RuTracker сохранены локально');
  };

  return (
    <>
      <section className="set-group">
        <div className="set-group-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ArgusIcon name="search" size={14} />
            Поиск, JacRed и трекеры
          </span>
          <UiButton
            size="xs"
            variant={secrets.has_rutracker_cookie ? 'accent' : 'default'}
            onClick={() => void tauriBridge.openRutrackerAuthWindow()}
          >
            {secrets.has_rutracker_cookie ? 'Войти в RuTracker (WebView2) ✓' : 'Войти в RuTracker (WebView2)'}
          </UiButton>
        </div>

        <UiSettingsRow
          icon="globe"
          title="RuTor"
          subtitle="Включить поиск по зеркалам RuTor"
          statusNode={<UiBadge tone={cfg.enable_rutor ? 'emerald' : 'default'}>{cfg.enable_rutor ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.enable_rutor} onChange={(v) => patch('enable_rutor', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="globe"
          title="RuTracker (cp1251)"
          subtitle="Прямой парсинг раздач (с учётом Cookie и прокси)"
          statusNode={<UiBadge tone={cfg.enable_rutracker ? 'emerald' : 'default'}>{cfg.enable_rutracker ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.enable_rutracker} onChange={(v) => patch('enable_rutracker', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="zap"
          title="JacRed (агрегатор)"
          subtitle="Одновременный опрос публичных зеркал (auto)"
          statusNode={<UiBadge tone={cfg.enable_jacred ? 'emerald' : 'default'}>{cfg.enable_jacred ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.enable_jacred} onChange={(v) => patch('enable_jacred', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="layout"
          title="Панель инспектора справа в «Поиске»"
          subtitle="Предпросмотр описания, рейтинга и файлов"
          statusNode={<UiBadge tone={cfg.show_search_inspector ? 'accent' : 'default'}>{cfg.show_search_inspector ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={<UiSwitch checked={cfg.show_search_inspector} onChange={(v) => patch('show_search_inspector', v)} label="Вкл" />}
        />
        <UiSettingsRow
          icon="clock"
          title="Сохранять историю поисковых запросов"
          subtitle={`Отдельно для каждой вкладки (в основном и простом режимах). Сохранено: ${histCount}`}
          statusNode={<UiBadge tone={saveHist ? 'emerald' : 'default'}>{saveHist ? 'Вкл' : 'Выкл'}</UiBadge>}
          controlNode={
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <UiSwitch
                checked={saveHist}
                onChange={(v) => {
                  setSearchHistoryEnabled(v);
                  onToast(v ? 'История поиска включена' : 'Новые запросы не будут сохраняться');
                }}
                label="Вкл"
              />
              <UiButton
                size="xs"
                disabled={histCount === 0}
                onClick={() => {
                  clearSearchHistory();
                  onToast('История поиска очищена');
                }}
              >
                Очистить
              </UiButton>
            </div>
          }
        />
        <UiSettingsRow
          icon="list"
          title="Сколько запросов показывать в истории"
          subtitle="Для центрального поиска и фильтра таблицы (по умолчанию 20, можно любое число от 1)"
          statusNode={<UiBadge tone="accent">{getSearchHistoryLimit()} шт.</UiBadge>}
          controlNode={
            <input
              type="number"
              min={1}
              max={1000}
              className="argus-inp mono"
              value={histLimit}
              style={{ width: 88, fontSize: 12, textAlign: 'right' }}
              onChange={(e) => {
                const raw = e.target.value;
                setHistLimit(raw);
                const parsed = Math.floor(Number(raw));
                if (Number.isFinite(parsed) && parsed >= 1) {
                  setSearchHistoryLimit(parsed);
                }
              }}
              onBlur={() => {
                const parsed = Math.floor(Number(histLimit));
                const next = Number.isFinite(parsed) && parsed >= 1 ? Math.min(1000, parsed) : DEFAULT_SEARCH_HISTORY_LIMIT;
                setSearchHistoryLimit(next);
                setHistLimit(String(next));
              }}
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Зеркала JacRed / Jackett</span>
          <UiBadge tone={probe?.ok ? 'emerald' : probe ? 'amber' : 'default'}>
            {probe ? (probe.ok ? `${probe.latency_ms} мс · ${probe.hits}` : 'Ошибка') : 'auto'}
          </UiBadge>
        </div>

        <UiSettingsRow
          icon="layers"
          title="Выбор пресета зеркала"
          subtitle="В режиме «auto» опрашиваются все 12 публичных зеркал"
          statusNode={<UiBadge tone="accent">12 зеркал</UiBadge>}
          controlNode={
            <UiSelect
              value={presetValue}
              options={JACRED_MIRROR_PRESETS}
              onChange={(v) => patch('jacred_url', v)}
            />
          }
        />
        <UiSettingsRow
          icon="link"
          title="Свой URL JacRed / Jackett"
          subtitle="Несколько адресов можно указать через запятую"
          statusNode={<UiBadge>{cfg.jacred_url === 'auto' ? 'auto' : 'Custom'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="text"
                className="argus-inp mono"
                value={cfg.jacred_url}
                onChange={(e) => patch('jacred_url', e.target.value)}
                placeholder="auto или URL через запятую"
                style={{ flex: 1, fontSize: 11 }}
              />
              <UiButton variant="primary" size="xs" disabled={testing} onClick={() => void handleTest()}>
                {testing ? 'Проверка…' : 'Проверить'}
              </UiButton>
            </div>
          }
        />
        {probe && (
          <div style={{ padding: '8px 16px', fontSize: 11.2, color: probe.ok ? 'var(--accent)' : 'var(--amber)', borderBottom: '1px solid var(--border)' }}>
            {probe.message}
          </div>
        )}
        <UiSettingsRow
          icon="lock"
          title="API-ключ (для своего Jackett / JacRed)"
          subtitle="Хранится локально в search_keys.local.json"
          statusNode={<UiBadge tone={secrets.has_jacred_api_key ? 'emerald' : 'default'}>{secrets.has_jacred_api_key ? secrets.jacred_masked : 'Не задан'}</UiBadge>}
          controlNode={
            <input
              type="password"
              className="argus-inp mono"
              value={jacredKeyInput}
              onChange={(e) => setJacredKeyInput(e.target.value)}
              placeholder="API-ключ (опционально)…"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
      </section>

      <section className="set-group">
        <div className="set-group-head">
          <span>Зеркала RuTor / RuTracker, прокси и Cookie</span>
          <UiButton size="xs" onClick={handleAddOnion}>+ .onion (Tor)</UiButton>
        </div>

        <UiSettingsRow
          icon="globe"
          title="Зеркала RuTor"
          subtitle="Опрашиваются по порядку (через запятую)"
          statusNode={<UiBadge>HTTP</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp mono"
              value={cfg.rutor_url}
              onChange={(e) => patch('rutor_url', e.target.value)}
              placeholder="https://rutor.info"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
        <UiSettingsRow
          icon="globe"
          title="Зеркала RuTracker"
          subtitle="Адреса .onion автоматически идут через Tor"
          statusNode={<UiBadge>{cfg.rutracker_url.includes('.onion') ? 'Tor' : 'HTTPS'}</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp mono"
              value={cfg.rutracker_url}
              onChange={(e) => patch('rutracker_url', e.target.value)}
              placeholder="https://rutracker.org"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
        <UiSettingsRow
          icon="shield"
          title="Прокси для RuTracker"
          subtitle="socks5:// или http:// (необязательно при AmneziaWG)"
          statusNode={<UiBadge>{cfg.rutracker_proxy ? 'Задан' : 'Авто'}</UiBadge>}
          controlNode={
            <input
              type="text"
              className="argus-inp mono"
              value={cfg.rutracker_proxy}
              onChange={(e) => patch('rutracker_proxy', e.target.value)}
              placeholder="socks5://127.0.0.1:10809"
              style={{ width: '100%', fontSize: 11 }}
            />
          }
        />
        <UiSettingsRow
          icon="lock"
          title="Cookie авторизации RuTracker"
          subtitle="bb_session=... (или используйте кнопку WebView2 выше)"
          statusNode={<UiBadge tone={secrets.has_rutracker_cookie ? 'emerald' : 'default'}>{secrets.has_rutracker_cookie ? secrets.cookie_masked : 'Нет'}</UiBadge>}
          wide
          controlNode={
            <div style={{ display: 'flex', gap: 6, width: '100%' }}>
              <input
                type="password"
                className="argus-inp mono"
                value={cookieInput}
                onChange={(e) => setCookieInput(e.target.value)}
                placeholder="Вставьте bb_session=…"
                style={{ flex: 1, fontSize: 11 }}
              />
              <UiButton variant="primary" size="xs" onClick={() => void handleSaveSecrets()}>
                Сохранить
              </UiButton>
            </div>
          }
        />
        <UiSettingsRow
          icon="clock"
          title="Трекер новых серий сериалов"
          subtitle="Фоновая проверка выхода новых эпизодов по сохранённым раздачам"
          statusNode={<UiBadge tone="emerald">Авто</UiBadge>}
          controlNode={
            <UiButton
              size="xs"
              onClick={() => {
                window.dispatchEvent(new CustomEvent('asrx:check-series-updates'));
                onToast('Запущена проверка новых серий по сохранённым сериалам…');
              }}
            >
              Проверить сейчас
            </UiButton>
          }
        />
      </section>
    </>
  );
};
