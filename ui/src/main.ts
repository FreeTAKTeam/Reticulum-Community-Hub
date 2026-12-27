import { createApp } from "vue";
import { createPinia } from "pinia";
import "./stores/connection";
import App from "./App.vue";
import router from "./router";
import { useAppearanceStore } from "./stores/appearance";
import "./assets/base.css";
import "./assets/cosmic/index.css";

const app = createApp(App);

const pinia = createPinia();
app.use(pinia);
// Before mounting, so the first screen is already in the right style.
useAppearanceStore(pinia);
app.use(router);
app.mount("#app");
