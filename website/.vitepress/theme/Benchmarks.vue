<script setup>
import { benchmark } from "../../benchmarks.mjs";
import BenchmarkChart from "./BenchmarkChart.vue";
</script>

<template>
  <div class="benchmark-grid">
    <BenchmarkChart title="Start a TypeScript script" unit="ms" :values="benchmark.cases[1].values.map((value) => value[0])" />
    <BenchmarkChart title="Read a 1 MB file ×50" unit="ms" :values="benchmark.cases[2].values.map((value) => value[0])" />
    <BenchmarkChart title="Runtime binary size" unit="MiB" :values="benchmark.sizes[0].values" />
  </div>
  <p class="benchmark-caption">
    {{ benchmark.machine }} · {{ benchmark.date }} · median of {{ benchmark.runs }} runs, {{ benchmark.warmups }} warmups.
    kvik {{ benchmark.versions.kvik }} ({{ benchmark.commit }}), Bun {{ benchmark.versions.Bun }},
    Deno {{ benchmark.versions.Deno }}, Node.js {{ benchmark.versions["Node.js"] }}.
    Each chart has its own scale.
  </p>
</template>
