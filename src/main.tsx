import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import "./index.css";
import App from "./App";
import { applyTheme, storedTheme, ThemeProvider } from "./lib/theme";

// Light unless the user picked dark last time. Applied before the first render so the window never flashes.
applyTheme(storedTheme());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider>
      <App />
    </ThemeProvider>
  </StrictMode>,
);
