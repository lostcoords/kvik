import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-400-italic.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-sans/latin-700.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "@fontsource/ibm-plex-mono/latin-600.css";
import DefaultTheme from "vitepress/theme-without-fonts";
import { h } from "vue";
import BenchmarkResults from "./BenchmarkResults.vue";
import Benchmarks from "./Benchmarks.vue";
import InstallCommand from "./InstallCommand.vue";
import NotFound from "./NotFound.vue";
import ToolCards from "./ToolCards.vue";
import "../../styles/kvik.css";

export default {
  extends: DefaultTheme,
  Layout: () =>
    h(DefaultTheme.Layout, null, { "home-hero-info-after": () => h(InstallCommand), "not-found": () => h(NotFound) }),
  enhanceApp({ app }) {
    app.component("Benchmarks", Benchmarks);
    app.component("BenchmarkResults", BenchmarkResults);
    app.component("ToolCards", ToolCards);
  },
};
