import "./vendor/unuit/unuit.css";
import "./vendor/unuit/controls.css";
import "./vendor/unuit/decoration.css";
import "./vendor/unuit/motion.css";
import "./app.css";
import "./vendor/unuit/theme-preview.css";
import "./vendor/unuit/theme-bridge.css";
import "./appearance.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { waitLocale } from "svelte-i18n";
import { setupI18n } from "@usagi.network/un-i18n-svelte";
import { installDevIpcMock } from "./dev-ipc-mock";

installDevIpcMock();
await setupI18n();
await waitLocale();

const app = mount(App, {
	target: document.getElementById("app")!,
});

export default app;
