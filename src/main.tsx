import React from "react";
import ReactDOM from "react-dom/client";

import App from "./App";
import "./index.css";

const params = new URLSearchParams(window.location.search);
const view: "settings" | "overlay" =
  params.get("view") === "overlay" ? "overlay" : "settings";

document.body.classList.add(view === "overlay" ? "view-overlay" : "view-settings");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App view={view} />
  </React.StrictMode>
);
