import React from 'react';
import { logUiAction } from '../utils/activityLogger';

interface ErrorBoundaryState {
  error: Error | null;
  componentStack: string;
}

export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { error: null, componentStack: '' };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error, componentStack: '' };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo): void {
    const stackShort = (error.stack || '').split('\n').slice(0, 6).join('\n');
    const compShort = (info.componentStack || '').split('\n').filter(Boolean).slice(0, 6).join('\n');
    this.setState({ componentStack: compShort });
    console.error('[AsrX UI ErrorBoundary]', error, info.componentStack);
    try {
      logUiAction(
        'UI',
        'error',
        'Сбой отображения (ErrorBoundary)',
        error.message || String(error),
        {
          source: 'ErrorBoundary',
          details: [stackShort, compShort].filter(Boolean).join('\n---\n'),
        }
      );
    } catch {
      // ignore logger errors inside crash boundary
    }
  }

  handleRescue = () => {
    try {
      localStorage.removeItem('asrx.design.v2');
      localStorage.removeItem('asrx.layout.v2');
      localStorage.removeItem('asrx.settings.v2');
      localStorage.removeItem('asrx.table_v2_tabs.v2');
      localStorage.removeItem('asrx.header_config.v2');
    } catch {
      // ignore storage errors
    }
    window.location.reload();
  };

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div
        style={{
          width: '100vw',
          height: '100vh',
          background: 'var(--bg-base, #090a0d)',
          color: 'var(--text, #e6eaf0)',
          fontFamily: "'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif",
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: 24,
          boxSizing: 'border-box',
        }}
      >
        <div
          style={{
            maxWidth: 540,
            width: '100%',
            background: 'var(--bg-surface, #181a1f)',
            border: '1px solid var(--border, #2a2f38)',
            borderRadius: 8,
            padding: 20,
            display: 'flex',
            flexDirection: 'column',
            gap: 12,
          }}
        >
          <strong style={{ fontSize: 15, color: 'var(--rose, #fb7185)' }}>
            AsrX — сбой отображения интерфейса
          </strong>
          <div style={{ fontSize: 12.5, color: 'var(--text-muted, #949ba8)', lineHeight: 1.45 }}>
            Произошла ошибка при инициализации интерфейса. Вы можете перезагрузить окно или сбросить локальную разметку.
          </div>
          <pre
            style={{
              margin: 0,
              padding: 10,
              borderRadius: 5,
              background: 'var(--bg-input, #111317)',
              border: '1px solid var(--border, #2a2f38)',
              color: 'var(--text, #e6eaf0)',
              fontSize: 11.2,
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
              maxHeight: 180,
              overflow: 'auto',
            }}
          >
            {this.state.error.message || String(this.state.error)}
            {this.state.componentStack ? `\n${this.state.componentStack}` : ''}
          </pre>
          <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
            <button
              type="button"
              onClick={() => window.location.reload()}
              style={{
                padding: '6px 12px',
                borderRadius: 5,
                border: '1px solid var(--border, #2a2f38)',
                background: 'var(--bg-elevated, #232327)',
                color: 'var(--text, #e6eaf0)',
                cursor: 'pointer',
                fontSize: 12,
              }}
            >
              Перезагрузить
            </button>
            <button
              type="button"
              onClick={this.handleRescue}
              style={{
                padding: '6px 12px',
                borderRadius: 5,
                border: '1px solid #22d3ee',
                background: 'rgba(34, 211, 238, 0.16)',
                color: '#22d3ee',
                cursor: 'pointer',
                fontSize: 12,
                fontWeight: 600,
              }}
            >
              Сбросить UI (Rescue)
            </button>
          </div>
        </div>
      </div>
    );
  }
}
