import DefaultTheme from "vitepress/theme";
import { h } from "vue";
import BenchmarkResults from "./BenchmarkResults.vue";
import Benchmarks from "./Benchmarks.vue";
import InstallCommand from "./InstallCommand.vue";
import ToolCards from "./ToolCards.vue";
import "../../styles/kvik.css";

export default {
  extends: DefaultTheme,
  Layout: () => h(DefaultTheme.Layout, null, { "home-hero-info-after": () => h(InstallCommand) }),
  enhanceApp({ app }) {
    app.component("Benchmarks", Benchmarks);
    app.component("BenchmarkResults", BenchmarkResults);
    app.component("ToolCards", ToolCards);
  },
};
