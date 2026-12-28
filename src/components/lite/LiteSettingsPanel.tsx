import React, { useEffect, useState } from 'react';
import {
  Type,
  Shield,
  PlayCircle,
  SlidersHorizontal,
  Image,
  History,
  Lock,
  Trash2,
} from 'lucide-react';
import { modulesBridge } from '../../api/modulesBridge';
import type { PlayerSettingsConfig } from '../../types/modules234';
import type { RowDisplaySettings, TableV2Config } from '../../types/tableV2';
import {
  DEFAULT_EXPANDED_HEADER_SCALE_PCT,
  DEFAULT_EXPANDED_POSTER_PX,
} from '../../utils/mediaText';
import { logUiAction } from '../../utils/activityLogger';
import {
  clearSearchHistory,
  getTotalSearchHistoryCount,
  isSearchHistoryEnabled,
  SEARCH_HISTORY_EVENT,
  setSearchHistoryEnabled,
} from '../../utils/searchHistoryStore';
import { RowSizeSliders } from '../table/RowSizeSliders';
import type { LiteVpnState } from './LiteAlertBar';
import type { LiteScaleId } from './litePrefsStore';

export type { LiteScaleId };

interface LiteSettingsPanelProps {
  scale: LiteScaleId;
  lockColumns: boolean;
  protectExitLite: boolean;
  vpnState: LiteVpnState;
  moviesTableConfig: TableV2Config;
  downloadsTableConfig: TableV2Config;
  musicRowDisplay: RowDisplaySettings;
  clipsRowDisplay: RowDisplaySettings;
  onUpdateTableConfig: (scopeKey: 'lite::movies' | 'lite::downloads', next: TableV2Config) => void;
  onChangeMusicRowDisplay: (next: RowDisplaySettings) => void;
  onChangeClipsRowDisplay: (next: RowDisplaySettings) => void;
  onOpenTableConfig?: (scopeKey: 'lite::movies' | 'lite::downloads', initialTab?: 'columns' | 'view' | 'summary') => void;
  onChangeScale: (next: LiteScaleId) => void;
  onChangeLockColumns: (locked: boolean) => void;
  onChangeProtectExitLite: (enabled: boolean) => void;
  onToggleVpn: () => void;
  onOpenFullSettings: () => void;
  onToast: (msg: string) => void;
}

const SCALE_OPTIONS: { id: LiteScaleId; label: string; desc: string }[] = [
  { id: 'normal', label: 'Стандарт', desc: '100%' },
  { id: 'large', label: 'Крупный', desc: '115%' },
  { id: 'xlarge', label: 'Очень крупный', desc: '128%' },
];

type LiteRowScope = 'movies' | 'downloads' | 'music' | 'clips';

export const LiteSettingsPanel: React.FC<LiteSettingsPanelProps> = ({
  scale,
  lockColumns,
  protectExitLite,
  vpnState,
  moviesTableConfig,
  downloadsTableConfig,
  musicRowDisplay,
  clipsRowDisplay,
  onUpdateTableConfig,
  onChangeMusicRowDisplay,
  onChangeClipsRowDisplay,
  onOpenTableConfig,
  onChangeScale,
  onChangeLockColumns,
  onChangeProtectExitLite,
  onToggleVpn,
  onOpenFullSettings,
  onToast,
}) => {
  const [playerCfg, setPlayerCfg] = useState<PlayerSettingsConfig | null>(null);
  const [savingPlayer, setSavingPlayer] = useState(false);
  const [saveHistory, setSaveHistory] = useState(() => isSearchHistoryEnabled());
  const [historyCount, setHistoryCount] = useState(() => getTotalSearchHistoryCount());
  const [rowScope, setRowScope] = useState<LiteRowScope>('movies');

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

  const isTableBackedScope = rowScope === 'movies' || rowScope === 'downloads';
  const activeTableCfg = rowScope === 'downloads' ? downloadsTableConfig : moviesTableConfig;
  const activeTableScopeKey = rowScope === 'downloads' ? 'lite::downloads' : 'lite::movies';
  const activeSimpleDisplay = rowScope === 'music' ? musicRowDisplay : clipsRowDisplay;

  const activeRowDisplay: RowDisplaySettings = isTableBackedScope
    ? {
        rowViewMode: activeTableCfg.rowViewMode ?? 'expanded_poster',
        expandedPosterPx: activeTableCfg.expandedPosterPx ?? DEFAULT_EXPANDED_POSTER_PX,
        expandedHeaderScalePct: activeTableCfg.expandedHeaderScalePct ?? DEFAULT_EXPANDED_HEADER_SCALE_PCT,
        expandedShowDesc: activeTableCfg.expandedShowDesc ?? true,
      }
    : activeSimpleDisplay;

  const patchRowDisplay = (patch: Partial<RowDisplaySettings>) => {
    if (isTableBackedScope) {
      onUpdateTableConfig(activeTableScopeKey, { ...activeTableCfg, ...patch });
    } else if (rowScope === 'music') {
      onChangeMusicRowDisplay({ ...musicRowDisplay, ...patch });
    } else {
      onChangeClipsRowDisplay({ ...clipsRowDisplay, ...patch });
    }
  };

  const scopeLabels: Record<LiteRowScope, string> = {
    movies: 'Фильмы',
    downloads: 'Загрузки',
    music: 'Музыка',
    clips: 'Видеоклипы',
  };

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
            <h3>Вид строк и настройки таблиц</h3>
            <p>Переключайте «Компактный» и «Расширенный с постером» отдельно для каждой вкладки.</p>
          </div>
        </div>
        <div className="lite-setting-options">
          {(['movies', 'downloads', 'music', 'clips'] as LiteRowScope[]).map((id) => (
            <button
              key={id}
              type="button"
              className={`lite-chip${rowScope === id ? ' active' : ''}`}
              onClick={() => setRowScope(id)}
            >
              {scopeLabels[id]}
            </button>
          ))}
          {isTableBackedScope && onOpenTableConfig && (
            <button
              type="button"
              className="lite-btn lite-btn-sm"
              style={{ marginLeft: 'auto' }}
              onClick={() => onOpenTableConfig(activeTableScopeKey, 'columns')}
            >
              Столбцы и пресеты…
            </button>
          )}
        </div>
        <RowSizeSliders
          compact
          scopeLabel={`Лайт · ${scopeLabels[rowScope]}`}
          hideWidthScale={!isTableBackedScope}
          rowHeightPx={isTableBackedScope ? (activeTableCfg.rowHeightPx ?? 38) : 44}
          defaultRowHeightPx={38}
          isCustomHeight={isTableBackedScope ? activeTableCfg.rowHeightPx !== undefined : false}
          widthScalePct={isTableBackedScope ? (activeTableCfg.widthScalePct ?? 100) : 100}
          rowViewMode={activeRowDisplay.rowViewMode}
          expandedPosterPx={activeRowDisplay.expandedPosterPx}
          expandedHeaderScalePct={activeRowDisplay.expandedHeaderScalePct}
          expandedShowDesc={activeRowDisplay.expandedShowDesc}
          descCheckboxLabel={
            rowScope === 'music'
              ? 'Показывать альбом и детали трека'
              : rowScope === 'clips'
                ? 'Показывать канал и детали клипа'
                : 'Показывать описание фильма (2–3 строки)'
          }
          onChangeRowHeight={(px) => {
            if (isTableBackedScope) onUpdateTableConfig(activeTableScopeKey, { ...activeTableCfg, rowHeightPx: px });
          }}
          onResetRowHeight={() => {
            if (isTableBackedScope) onUpdateTableConfig(activeTableScopeKey, { ...activeTableCfg, rowHeightPx: undefined });
          }}
          onChangeWidthScale={(pct) => {
            if (isTableBackedScope) {
              onUpdateTableConfig(activeTableScopeKey, { ...activeTableCfg, widthScalePct: pct === 100 ? undefined : pct });
            }
          }}
          onResetWidthScale={() => {
            if (isTableBackedScope) onUpdateTableConfig(activeTableScopeKey, { ...activeTableCfg, widthScalePct: undefined });
          }}
          onChangeRowViewMode={(mode) => patchRowDisplay({ rowViewMode: mode })}
          onChangeExpandedPosterPx={(px) => patchRowDisplay({ expandedPosterPx: px })}
          onChangeExpandedHeaderScalePct={(pct) => patchRowDisplay({ expandedHeaderScalePct: pct })}
          onChangeExpandedShowDesc={(show) => patchRowDisplay({ expandedShowDesc: show })}
        />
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
