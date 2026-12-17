import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { I18nProvider } from "./i18n";
import { applyAppearance, applyCachedTheme, loadAppearance } from "./theme";
import "./styles.css";

// Aplica el aspecto recordado antes de montar React para evitar destellos.
applyCachedTheme();
applyAppearance(loadAppearance());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <I18nProvider>
      <App />
    </I18nProvider>
  </React.StrictMode>,
);
