<script setup>
import { benchmark } from "../../benchmarks.mjs";
import BenchmarkChart from "./BenchmarkChart.vue";

const startup = benchmark.cases.find((result) => result.name === "hello (TS)");
const files = benchmark.cases.find((result) => result.name === "read a 1 MB file x50");
const binary = benchmark.sizes.find((result) => result.name === "Runtime binary");
</script>

<template>
  <div class="benchmark-grid">
    <BenchmarkChart :title="startup.title" metric="elapsed" :values="startup.values.map((value) => value[0])" />
    <BenchmarkChart :title="files.title" metric="elapsed" :values="files.values.map((value) => value[0])" />
    <BenchmarkChart :title="binary.title" metric="size" :values="binary.values" />
  </div>
  <p class="benchmark-caption">
    {{ benchmark.machine }} · {{ benchmark.date }} · median of {{ benchmark.runs }} runs, {{ benchmark.warmups }} warmups.
    kvik {{ benchmark.versions.kvik }} ({{ benchmark.commit }}), Bun {{ benchmark.versions.Bun }},
    Deno {{ benchmark.versions.Deno }}, Node.js {{ benchmark.versions["Node.js"] }}.
    Each chart has its own scale. The file workload uses Node APIs on kvik, Bun, and Node.js, and Deno’s file API.
  </p>
</template>
