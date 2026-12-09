<script setup>
import { benchmark } from "../../benchmarks.mjs";
import BenchmarkChart from "./BenchmarkChart.vue";

const hello = benchmark.cases.find((result) => result.name === "hello (JS)");
const binary = benchmark.sizes.find((result) => result.name === "Runtime binary");
</script>

<template>
  <div class="benchmark-grid">
    <BenchmarkChart :workload="hello.name" title="Startup" metric="elapsed" lead :values="hello.values.map((value) => value[0])" />
    <BenchmarkChart :workload="hello.name" title="Memory" metric="memory" lead :values="hello.values.map((value) => value[2])" />
    <BenchmarkChart :workload="binary.name" title="Binary size" metric="size" lead :values="binary.values" />
  </div>
  <p class="benchmark-caption">
    A JavaScript file that prints hello. {{ benchmark.machine }} · {{ benchmark.date }} · median of
    {{ benchmark.runs }} runs. kvik {{ benchmark.versions.kvik }}, Bun {{ benchmark.versions.Bun }}, Node.js
    {{ benchmark.versions["Node.js"] }}. <a href="/docs/benchmarks">All results and method →</a>
  </p>
</template>
