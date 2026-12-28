import React, { useEffect, useState } from 'react';
import { Type, Shield, PlayCircle, SlidersHorizontal } from 'lucide-react';
import { modulesBridge } from '../../api/modulesBridge';
import type { PlayerSettingsConfig } from '../../types/modules234';
import { logUiAction } from '../../utils/activityLogger';
import type { LiteVpnState } from './LiteAlertBar';

export type LiteScaleId = 'normal' | 'large' | 'xlarge';

interface LiteSettingsPanelProps {
  scale: LiteScaleId;
  vpnState: LiteVpnState;
  onChangeScale: (next: LiteScaleId) => void;
  onToggleVpn: () => void;
  onOpenFullSettings: () => void;
  onToast: (msg: string) => void;
}

const SCALE_OPTIONS: { id: LiteScaleId; label: string; desc: string }[] = [
  { id: 'normal', label: 'Стандарт', desc: '100%' },
  { id: 'large', label: 'Крупный', desc: '115%' },
  { id: 'xlarge', label: 'Очень крупный', desc: '128%' },
];

export const LiteSettingsPanel: React.FC<LiteSettingsPanelProps> = ({
  scale,
  vpnState,
  onChangeScale,
  onToggleVpn,
  onOpenFullSettings,
  onToast,
}) => {
  const [playerCfg, setPlayerCfg] = useState<PlayerSettingsConfig | null>(null);
  const [savingPlayer, setSavingPlayer] = useState(false);

  useEffect(() => {
    void modulesBridge
      .loadPlayer()
      .then(setPlayerCfg)
      .catch(() => undefined);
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
