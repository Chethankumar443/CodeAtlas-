import React from 'react';
import ReactDOM from 'react-dom/client';
import './styles/globals.css';
import AppDashboard from './islands/AppDashboard';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <AppDashboard />
  </React.StrictMode>
);
