// Lazy-split entry: `#ghost` loads only the tiny ghost-text view (no Settings views or Playground JS),
// keeping the ghost WebView2 process faster and lighter on memory.
import { mount } from "svelte";
import "./app.css";

const dark = window.matchMedia("(prefers-color-scheme: dark)");
const theme = () => document.documentElement.setAttribute("data-theme", dark.matches ? "dark" : "light");
theme();
dark.addEventListener("change", theme);

const target = document.getElementById("app")!;

async function boot() {
  if (location.hash === "#ghost") {
    const { default: Ghost } = await import("./views/Ghost.svelte");
    return mount(Ghost, { target });
  }
  const { default: App } = await import("./App.svelte");
  return mount(App, { target });
}

export default boot();
