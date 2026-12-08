import DefaultTheme from "vitepress/theme";
import BenchmarkResults from "./BenchmarkResults.vue";
import Benchmarks from "./Benchmarks.vue";
import "../../styles/kvik.css";

export default {
  extends: DefaultTheme,
  enhanceApp({ app }) {
    app.component("Benchmarks", Benchmarks);
    app.component("BenchmarkResults", BenchmarkResults);
  },
};
