import { createRoot } from 'react-dom/client';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import { SplashWindowApp } from './components/SplashWindowApp.tsx';
import { initPortableUiState } from './utils/portableUiState.ts';
import './index.css';

const isSplashWindow =
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('splash') === '1';

function mountApp() {
  createRoot(document.getElementById('root')!).render(
    <ErrorBoundary>{isSplashWindow ? <SplashWindowApp /> : <App />}</ErrorBoundary>
  );
}

if (isSplashWindow) {
  mountApp();
} else {
  const t0 = typeof performance !== 'undefined' ? performance.now() : Date.now();
  // Hydrate portable UserData/ui_state.json BEFORE first render (with 600 ms safety cap).
  void Promise.race([
    initPortableUiState(),
    new Promise<void>((resolve) => window.setTimeout(resolve, 600)),
  ]).finally(() => {
    const hydrateMs = Math.max(0, Math.round((typeof performance !== 'undefined' ? performance.now() : Date.now()) - t0));
    (window as unknown as { __asrxBootStats?: { hydrateMs: number; mountMs: number } }).__asrxBootStats = {
      hydrateMs,
      mountMs: Date.now(),
    };
    mountApp();
  });
}
