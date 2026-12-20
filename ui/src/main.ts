import { createApp } from "vue";
import { createPinia } from "pinia";
import "./stores/connection";
import App from "./App.vue";
import router from "./router";
import "./assets/base.css";
import "./assets/cosmic/index.css";

const app = createApp(App);

app.use(createPinia());
app.use(router);
app.mount("#app");
