import React, { useCallback, useEffect, useState } from 'react';
import { Tv, RefreshCw, X } from 'lucide-react';
import {
  parityBridge,
  setPreferredDlnaTv,
  type DlnaTvDevice,
} from '../../api/parityBridge';
import type { MediaRow } from '../../types/argus';
import { logUiAction } from '../../utils/activityLogger';

interface LiteCastModalProps {
  row: MediaRow | null;
  isTauri: boolean;
  onClose: () => void;
  onCastToTv: (row: MediaRow, preferredControlUrl?: string) => void;
  onToast: (msg: string) => void;
}

export const LiteCastModal: React.FC<LiteCastModalProps> = ({
  row,
  isTauri,
  onClose,
  onCastToTv,
  onToast,
}) => {
  const [devices, setDevices] = useState<DlnaTvDevice[]>([]);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const scan = useCallback(async () => {
    setScanning(true);
    setError(null);
    try {
      if (!isTauri) {
        setDevices([]);
        setError('Поиск телевизоров работает в установленном приложении AsrX.');
        return;
      }
      const list = await parityBridge.discoverTvs(2600);
      setDevices(list);
      logUiAction('DLNA', 'ok', 'Поиск ТВ (Лайт-режим)', `Найдено: ${list.length}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(`Не удалось найти телевизоры: ${msg}`);
      logUiAction('DLNA', 'warn', 'Ошибка поиска ТВ (Лайт-режим)', msg);
    } finally {
      setScanning(false);
    }
  }, [isTauri]);

  useEffect(() => {
    void scan();
  }, [scan]);

  const handleSelect = (tv: DlnaTvDevice) => {
    setPreferredDlnaTv(tv.control_url);
    if (row) {
      onCastToTv(row, tv.control_url);
    } else {
      onToast(`Выбран телевизор: ${tv.name}`);
    }
    onClose();
  };

  return (
    <div className="lite-modal-overlay" onClick={onClose} role="dialog" aria-modal="true">
      <div className="lite-modal-card lite-modal-narrow" onClick={(e) => e.stopPropagation()}>
        <div className="lite-modal-head">
          <div>
            <h2 className="lite-tv-modal-title">
              <Tv size={22} /> Передать на телевизор
            </h2>
            <p className="lite-modal-sub">
              {row ? `Фильм: «${row.title}»` : 'Выберите телевизор в домашней сети'}
            </p>
          </div>
          <button
            type="button"
            className="lite-modal-close"
            onClick={onClose}
            aria-label="Закрыть окно"
          >
            <X size={22} />
          </button>
        </div>

        <div className="lite-tv-list">
          {scanning ? (
            <div className="lite-empty">
              Ищем телевизоры в вашей Wi-Fi сети…
            </div>
          ) : devices.length > 0 ? (
            devices.map((tv) => (
              <button
                key={tv.control_url}
                type="button"
                className="lite-tv-item"
                onClick={() => handleSelect(tv)}
              >
                <div className="lite-tv-info">
                  <strong>{tv.name || 'Телевизор'}</strong>
                  <span>
                    {[tv.manufacturer, tv.model, tv.host_ip].filter(Boolean).join(' · ') || 'Готов к показу'}
                  </span>
                </div>
                <span className="lite-btn lite-btn-play">Включить</span>
              </button>
            ))
          ) : (
            <div className="lite-empty">
              {error ||
                'Телевизоры пока не найдены. Проверьте, что телевизор включён и подключён к той же Wi-Fi сети, что и компьютер.'}
            </div>
          )}
        </div>

        <div className="lite-modal-actions">
          <button
            type="button"
            className="lite-btn lite-btn-dl lite-btn-lg"
            onClick={() => void scan()}
            disabled={scanning}
          >
            <RefreshCw size={17} />
            <span>{scanning ? 'Поиск…' : 'Искать снова'}</span>
          </button>
          <button type="button" className="lite-btn lite-btn-dl lite-btn-lg" onClick={onClose}>
            Закрыть
          </button>
        </div>
      </div>
    </div>
  );
};
