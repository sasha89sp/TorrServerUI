import { createRoot } from 'react-dom/client';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import { SplashWindowApp } from './components/SplashWindowApp.tsx';
import './index.css';

const isSplashWindow =
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('splash') === '1';

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>{isSplashWindow ? <SplashWindowApp /> : <App />}</ErrorBoundary>
);
