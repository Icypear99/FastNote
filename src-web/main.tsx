import React from 'react';
import ReactDOM from 'react-dom/client';
import {LayerProvider} from '@astryxdesign/core/Layer';
import {QueryClient, QueryClientProvider} from '@tanstack/react-query';
import '@astryxdesign/core/reset.css';
import '@astryxdesign/core/astryx.css';
import '@astryxdesign/theme-neutral/theme.css';
import './shared/styles/base.css';
import './shared/styles/layout.css';
import './shared/styles/components.css';
import './shared/styles/features.css';
import App from './app/App';

const queryClient = new QueryClient({
  defaultOptions: {queries: {staleTime: 5_000, refetchOnWindowFocus: false, retry: 1}},
});

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <LayerProvider toast={{position: 'topEnd', maxVisible: 4}}>
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>
    </LayerProvider>
  </React.StrictMode>,
);
