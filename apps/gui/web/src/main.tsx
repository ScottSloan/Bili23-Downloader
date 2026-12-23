import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { system } from "./core/api";
import { initLang } from "./i18n";
import "./global.css";

/** 界面语言由 core 给出；其余模块顶层就要用译文，所以定下语言之后才加载 */
async function start() {
  try {
    await initLang((await system.status()).language);
  } catch (e) {
    console.warn("没有取到界面语言，使用中文", e);
  }
  const { App } = await import("./App");
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}

void start();
