import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { QuickSearchWindow } from "./views/QuickSearchWindow";
import "./index.css";

const isQuickSearch = window.location.hash === "#/quicksearch";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isQuickSearch ? <QuickSearchWindow /> : <App />}
  </React.StrictMode>,
);
