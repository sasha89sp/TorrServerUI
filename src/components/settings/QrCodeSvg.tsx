import React, { useEffect, useState } from 'react';
import QRCode from 'qrcode';

interface QrCodeSvgProps {
  value: string;
  size?: number;
  title?: string;
}

export const QrCodeSvg: React.FC<QrCodeSvgProps> = ({ value, size = 112, title }) => {
  const [dataUrl, setDataUrl] = useState<string>('');

  useEffect(() => {
    let active = true;
    const text = (value || '').trim();
    if (!text) {
      setDataUrl('');
      return;
    }
    void QRCode.toString(text, {
      type: 'svg',
      margin: 1,
      errorCorrectionLevel: 'M',
      color: { dark: '#111317', light: '#ffffff' },
    })
      .then((svgStr) => {
        if (!active) return;
        const encoded = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgStr)}`;
        setDataUrl(encoded);
      })
      .catch(() => {
        if (active) setDataUrl('');
      });
    return () => {
      active = false;
    };
  }, [value]);

  if (!dataUrl) {
    return (
      <div
        style={{
          width: size,
          height: size,
          borderRadius: 6,
          background: '#fff',
          color: '#111317',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: 10,
          flexShrink: 0,
        }}
      >
        QR…
      </div>
    );
  }

  return (
    <div
      title={title || value}
      style={{
        width: size,
        height: size,
        padding: 4,
        borderRadius: 6,
        background: '#ffffff',
        border: '1px solid var(--border)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
      }}
    >
      <img
        src={dataUrl}
        alt={title || `QR: ${value}`}
        style={{ width: '100%', height: '100%', display: 'block' }}
      />
    </div>
  );
};
