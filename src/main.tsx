import "@fontsource/mukta/400.css";
import "@fontsource/mukta/500.css";
import "@fontsource/mukta/600.css";
import "@fontsource-variable/noto-serif-devanagari/wght.css";
import "./styles.css";
import { createRoot } from "react-dom/client";
import { MAC } from "./api.ts";
import { App } from "./app.tsx";
import { start } from "./store.ts";

document.documentElement.classList.toggle("mac", MAC);
void start()
  .catch(() => {})
  .finally(() => createRoot(document.getElementById("root")!).render(<App />));
