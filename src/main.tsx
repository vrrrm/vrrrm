import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { blockReload } from "./reload";
import "./styles.css";

// 画面を作っている間は、読み直して確かめられるようにする
if (!import.meta.env.DEV) blockReload();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
