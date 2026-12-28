import React, { useEffect, useState } from 'react';
import {
  Type,
  Shield,
  PlayCircle,
  SlidersHorizontal,
  Columns3,
  Image,
  History,
  Lock,
  ArrowUp,
  ArrowDown,
  RotateCcw,
  Trash2,
} from 'lucide-react';
import { modulesBridge } from '../../api/modulesBridge';
import type { PlayerSettingsConfig } from '../../types/modules234';
import { logUiAction } from '../../utils/activityLogger';
import {
  clearSearchHistory,
  getTotalSearchHistoryCount,
  isSearchHistoryEnabled,
  SEARCH_HISTORY_EVENT,
  setSearchHistoryEnabled,
} from '../../utils/searchHistoryStore';
import type { LiteVpnState } from './LiteAlertBar';
import type { LiteScaleId } from './litePrefsStore';
import {
  LITE_TABLE_LABELS,
  type LiteColumnsState,
  type LiteTableId,
} from './liteColumnConfig';

export type { LiteScaleId };

interface LiteSettingsPanelProps {
  scale: LiteScaleId;
  posterZoom: number;
  lockColumns: boolean;
  protectExitLite: boolean;
  vpnState: LiteVpnState;
  columnsState: LiteColumnsState;
  onChangeScale: (next: LiteScaleId) => void;
  onChangePosterZoom: (next: number) => void;
  onChangeLockColumns: (locked: boolean) => void;
  onChangeProtectExitLite: (enabled: boolean) => void;
  onToggleVpn: () => void;
  onToggleColumn: (tableId: LiteTableId, colId: string) => void;
  onMoveColumn: (tableId: LiteTableId, colId: string, delta: -1 | 1) => void;
  onResetColumns: (tableId: LiteTableId) => void;
  onOpenFullSettings: () => void;
  onToast: (msg: string) => void;
}

const SCALE_OPTIONS: { id: LiteScaleId; label: string; desc: string }[] = [
  { id: 'normal', label: 'Стандарт', desc: '100%' },
  { id: 'large', label: 'Крупный', desc: '115%' },
  { id: 'xlarge', label: 'Очень крупный', desc: '128%' },
];

const TABLE_TABS: LiteTableId[] = ['movies', 'music', 'clips', 'downloads'];

export const LiteSettingsPanel: React.FC<LiteSettingsPanelProps> = ({
  scale,
  posterZoom,
  lockColumns,
  protectExitLite,
  vpnState,
  columnsState,
  onChangeScale,
  onChangePosterZoom,
  onChangeLockColumns,
  onChangeProtectExitLite,
  onToggleVpn,
  onToggleColumn,
  onMoveColumn,
  onResetColumns,
  onOpenFullSettings,
  onToast,
}) => {
  const [playerCfg, setPlayerCfg] = useState<PlayerSettingsConfig | null>(null);
  const [savingPlayer, setSavingPlayer] = useState(false);
  const [activeTable, setActiveTable] = useState<LiteTableId>('movies');
  const [saveHistory, setSaveHistory] = useState(() => isSearchHistoryEnabled());
  const [historyCount, setHistoryCount] = useState(() => getTotalSearchHistoryCount());

  useEffect(() => {
    void modulesBridge
      .loadPlayer()
      .then(setPlayerCfg)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    const sync = () => {
      setSaveHistory(isSearchHistoryEnabled());
      setHistoryCount(getTotalSearchHistoryCount());
    };
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, []);

  const setEmbedded = async (embedded: boolean) => {
    if (!playerCfg) return;
    setSavingPlayer(true);
    try {
      const next = { ...playerCfg, use_embedded_player: embedded };
      await modulesBridge.savePlayer(next);
      setPlayerCfg(next);
      logUiAction('Лайт-режим', 'ok', 'Изменён плеер', embedded ? 'Встроенный' : 'Внешний');
      onToast(
        embedded
          ? 'Видео будет открываться во встроенном плеере'
          : 'Видео будет открываться во внешнем плеере'
      );
    } catch (err) {
      onToast(`Не удалось сохранить настройку: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSavingPlayer(false);
    }
  };

  const tableCols = columnsState[activeTable];

  return (
    <div className="lite-settings">
      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <Type size={22} />
          <div>
            <h3>Размер текста и кнопок</h3>
            <p>Выберите удобный масштаб для чтения на вашем экране.</p>
          </div>
        </div>
        <div className="lite-setting-options">
          {SCALE_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className={`lite-choice-btn${scale === opt.id ? ' active' : ''}`}
              onClick={() => onChangeScale(opt.id)}
            >
              <strong>{opt.label}</strong>
              <span>{opt.desc}</span>
            </button>
          ))}
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <Image size={22} />
          <div>
            <h3>Размер постера и описания: {posterZoom}%</h3>
            <p>Чем крупнее постер, тем выше строка и тем больше текста описания видно сразу (верхняя строка с данными остаётся на месте).</p>
          </div>
        </div>
        <div className="lite-poster-slider-row">
          <span>70%</span>
          <input
            type="range"
            min={70}
            max={200}
            step={5}
            value={posterZoom}
            onChange={(e) => onChangePosterZoom(Number(e.target.value))}
            aria-label="Размер постера"
          />
          <span>200%</span>
        </div>
        <div className="lite-setting-options">
          {[80, 110, 150, 200].map((val) => (
            <button
              key={val}
              type="button"
              className={`lite-chip${posterZoom === val ? ' active' : ''}`}
              onClick={() => onChangePosterZoom(val)}
            >
              {val === 110 ? '110% (по умолч.)' : `${val}%`}
            </button>
          ))}
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <History size={22} />
          <div>
            <h3>История поисковых запросов</h3>
            <p>Недавние запросы запоминаются отдельно для каждой вкладки (в основном и простом режимах). Сохранено: <strong>{historyCount}</strong>.</p>
          </div>
        </div>
        <div className="lite-setting-options">
          <label className="lite-col-toggle lite-switch-row">
            <input
              type="checkbox"
              checked={saveHistory}
              onChange={(e) => {
                setSearchHistoryEnabled(e.target.checked);
                logUiAction('Лайт-режим', 'ok', 'Сохранение истории поиска', e.target.checked ? 'Вкл' : 'Выкл');
                onToast(e.target.checked ? 'История поиска включена' : 'Новые запросы не будут сохраняться');
              }}
            />
            <span>Сохранять историю поиска</span>
          </label>
          <button
            type="button"
            className="lite-btn lite-btn-dl"
            disabled={historyCount === 0}
            onClick={() => {
              clearSearchHistory();
              logUiAction('Лайт-режим', 'ok', 'Очищена история поиска', 'Все вкладки');
              onToast('История поиска очищена');
            }}
          >
            <Trash2 size={15} />
            <span>Очистить историю</span>
          </button>
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <Lock size={22} />
          <div>
            <h3>Защита от случайных действий</h3>
            <p>Чтобы случайно не перетащить колонки мышкой или не выйти в сложный режим.</p>
          </div>
        </div>
        <div className="lite-col-list">
          <div className="lite-col-item">
            <label className="lite-col-toggle">
              <input
                type="checkbox"
                checked={lockColumns}
                onChange={(e) => onChangeLockColumns(e.target.checked)}
              />
              <span>Зафиксировать колонки в таблицах (запретить перетаскивание)</span>
            </label>
          </div>
          <div className="lite-col-item">
            <label className="lite-col-toggle">
              <input
                type="checkbox"
                checked={protectExitLite}
                onChange={(e) => onChangeProtectExitLite(e.target.checked)}
              />
              <span>Спрашивать подтверждение перед выходом в сложный режим</span>
            </label>
          </div>
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <Columns3 size={22} />
          <div>
            <h3>Колонки и порядок в таблицах</h3>
            <p>Скрывайте лишние колонки или меняйте их порядок. Когда фиксация выключена, колонки также можно перетаскивать за заголовки.</p>
          </div>
        </div>
        <div className="lite-col-tabs">
          {TABLE_TABS.map((tid) => (
            <button
              key={tid}
              type="button"
              className={`lite-chip${activeTable === tid ? ' active' : ''}`}
              onClick={() => setActiveTable(tid)}
            >
              {LITE_TABLE_LABELS[tid]}
            </button>
          ))}
        </div>
        <div className="lite-col-list">
          {tableCols.map((col, idx) => (
            <div key={col.id} className="lite-col-item">
              <label className="lite-col-toggle">
                <input
                  type="checkbox"
                  checked={col.visible || Boolean(col.locked)}
                  disabled={Boolean(col.locked)}
                  onChange={() => onToggleColumn(activeTable, col.id)}
                />
                <span>{col.label}</span>
                {col.locked && <small>всегда</small>}
              </label>
              <div className="lite-col-move">
                <button
                  type="button"
                  className="lite-btn lite-btn-icon lite-btn-sm"
                  disabled={idx === 0}
                  onClick={() => onMoveColumn(activeTable, col.id, -1)}
                  aria-label="Переместить выше"
                >
                  <ArrowUp size={15} />
                </button>
                <button
                  type="button"
                  className="lite-btn lite-btn-icon lite-btn-sm"
                  disabled={idx === tableCols.length - 1}
                  onClick={() => onMoveColumn(activeTable, col.id, 1)}
                  aria-label="Переместить ниже"
                >
                  <ArrowDown size={15} />
                </button>
              </div>
            </div>
          ))}
        </div>
        <div className="lite-setting-options">
          <button
            type="button"
            className="lite-btn lite-btn-dl"
            onClick={() => onResetColumns(activeTable)}
          >
            <RotateCcw size={15} />
            <span>Сбросить колонки «{LITE_TABLE_LABELS[activeTable]}»</span>
          </button>
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <Shield size={22} />
          <div>
            <h3>Защита и доступ к каталогам (VPN)</h3>
            <p>
              Сейчас:{' '}
              <strong>
                {vpnState === 'on'
                  ? 'Включён'
                  : vpnState === 'connecting'
                    ? 'Подключение…'
                    : 'Выключен'}
              </strong>
              . Если постеры или поиск не загружаются — включите VPN.
            </p>
          </div>
        </div>
        <div className="lite-setting-options">
          <button
            type="button"
            className={`lite-btn lite-btn-lg ${vpnState === 'on' ? 'lite-btn-dl' : 'lite-btn-play'}`}
            onClick={onToggleVpn}
          >
            {vpnState === 'on' ? 'Выключить VPN' : 'Включить VPN'}
          </button>
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <PlayCircle size={22} />
          <div>
            <h3>Чем открывать фильмы</h3>
            <p>Встроенный плеер запускается сразу. Внешний — через программу на компьютере.</p>
          </div>
        </div>
        <div className="lite-setting-options">
          <button
            type="button"
            disabled={savingPlayer || !playerCfg}
            className={`lite-choice-btn${playerCfg?.use_embedded_player !== false ? ' active' : ''}`}
            onClick={() => void setEmbedded(true)}
          >
            <strong>Встроенный плеер</strong>
            <span>Рекомендуется</span>
          </button>
          <button
            type="button"
            disabled={savingPlayer || !playerCfg}
            className={`lite-choice-btn${playerCfg?.use_embedded_player === false ? ' active' : ''}`}
            onClick={() => void setEmbedded(false)}
          >
            <strong>Внешний плеер</strong>
            <span>IINA / VLC / Системный</span>
          </button>
        </div>
      </section>

      <section className="lite-setting-card">
        <div className="lite-setting-head">
          <SlidersHorizontal size={22} />
          <div>
            <h3>Расширенные настройки</h3>
            <p>Выбор внешнего плеера, профили VPN, папки загрузок и диагностика.</p>
          </div>
        </div>
        <div className="lite-setting-options">
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-lg"
            onClick={onOpenFullSettings}
          >
            Открыть все настройки
          </button>
        </div>
      </section>
    </div>
  );
};
