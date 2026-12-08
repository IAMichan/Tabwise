// One bundle, two windows: `#ghost` is the click-through ghost-text window, everything else the Settings window.
import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import Ghost from "./views/Ghost.svelte";

const dark = window.matchMedia("(prefers-color-scheme: dark)");
const theme = () => document.documentElement.setAttribute("data-theme", dark.matches ? "dark" : "light");
theme();
dark.addEventListener("change", theme);

const target = document.getElementById("app")!;
export default location.hash === "#ghost" ? mount(Ghost, { target }) : mount(App, { target });
