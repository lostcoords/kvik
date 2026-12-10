<script setup>
import { ref } from "vue";
import { benchmark, metrics } from "../../benchmarks.mjs";
import BenchmarkChart from "./BenchmarkChart.vue";

const metric = ref("elapsed");
const startup = benchmark.cases.find((result) => result.name === "hello (TS)");
const binary = benchmark.sizes.find((result) => result.name === "Runtime binary");
const groups = [
  {
    title: "Start fast",
    description: "For short-lived commands, startup is part of the job.",
    workloads: ["hello (JS)", "hello (TS)"],
  },
  {
    title: "Work with files, processes, and HTTP",
    description: "Read data, run other tools, and call APIs.",
    workloads: ["read a 1 MB file x50", "spawn a process x20", "fetch x100 (local HTTP)"],
  },
  {
    title: "Keep the footprint small",
    description: "The runtime and a standalone executable, measured on disk.",
    size: true,
    workloads: ["Runtime binary", "Compiled hello"],
  },
  {
    title: "JavaScript workloads",
    description: "JSON processing and sustained computation. A different workload, a different trade-off.",
    workloads: ["JSON 10k objects x20", "CPU mix (fib, strings, Map, sort)"],
  },
].map((group) => ({
  ...group,
  results: group.workloads.map((name) =>
    (group.size ? benchmark.sizes : benchmark.cases).find((result) => result.name === name),
  ),
}));
</script>

<template>
  <div class="benchmark-results">
    <dl class="benchmark-highlights">
      <div>
        <dt>TypeScript hello</dt>
        <dd>{{ startup.values[0][0].toFixed(1) }} <span>ms</span></dd>
      </div>
      <div>
        <dt>Peak memory, same script</dt>
        <dd>{{ startup.values[0][2].toFixed(1) }} <span>MiB</span></dd>
      </div>
      <div>
        <dt>Runtime binary</dt>
        <dd>{{ binary.values[0].toFixed(1) }} <span>MiB</span></dd>
      </div>
    </dl>

    <fieldset class="benchmark-metrics">
      <legend>Compare runtime workloads</legend>
      <label v-for="name in ['elapsed', 'memory']" :key="name" :class="{ active: metric === name }">
        <input v-model="metric" type="radio" name="benchmark-metric" :value="name" />
        {{ metrics[name].label }}
      </label>
    </fieldset>
    <p class="benchmark-caption">
      Elapsed time is the time from launch to exit. Peak memory is the largest resident-memory footprint during that run.
      Lower is better. Each chart starts at zero and has its own scale.
    </p>

    <section v-for="group in groups" :key="group.title" class="benchmark-result-group">
      <h3>{{ group.title }}</h3>
      <p>{{ group.description }}</p>
      <div class="benchmark-grid">
        <BenchmarkChart
          v-for="result in group.results"
          :key="result.name"
          :workload="result.name"
          :title="result.title"
          :metric="group.size ? 'size' : metric"
          :values="group.size ? result.values : result.values.map((values) => values[metrics[metric].column])"
        />
      </div>
    </section>

    <p class="benchmark-caption">
      Measured {{ benchmark.date }} on {{ benchmark.machine }}.
      kvik {{ benchmark.versions.kvik }} at
      <a :href="`https://github.com/lostcoords/kvik/commit/${benchmark.commit}`">{{ benchmark.commit }}</a> (release build),
      Bun {{ benchmark.versions.Bun }}, and Node.js {{ benchmark.versions["Node.js"] }}.
      Median of {{ benchmark.runs }} runs after {{ benchmark.warmups }} warmups. System load was not recorded.
    </p>
  </div>
</template>
