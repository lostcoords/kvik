<script setup>
import { benchmark, runtimes } from "../../benchmarks.mjs";
</script>

<template>
  <p>
    Measured {{ benchmark.date }} on {{ benchmark.machine }}.
    kvik {{ benchmark.versions.kvik }} at
    <a :href="`https://github.com/lostcoords/kvik/commit/${benchmark.commit}`">{{ benchmark.commit }}</a> (release build),
    Bun {{ benchmark.versions.Bun }}, Deno {{ benchmark.versions.Deno }}, Node.js {{ benchmark.versions["Node.js"] }}.
    Median of {{ benchmark.runs }} runs after {{ benchmark.warmups }} warmups.
  </p>
  <p>Each cell: wall time (ms) / CPU time (ms) / peak resident memory (MiB). Lower is better.</p>
  <p class="benchmark-caption">Scroll the tables horizontally to compare all four runtimes.</p>
  <div class="benchmark-table" tabindex="0" role="region" aria-label="Runtime benchmark results">
    <table>
      <thead>
        <tr><th scope="col">Workload</th><th v-for="runtime in runtimes" :key="runtime" scope="col">{{ runtime }}</th></tr>
      </thead>
      <tbody>
        <tr v-for="result in benchmark.cases" :key="result.name">
          <th scope="row">{{ result.title }}</th>
          <td v-for="(values, index) in result.values" :key="index">{{ values.map((value) => value.toFixed(1)).join(" / ") }}</td>
        </tr>
      </tbody>
    </table>
  </div>
  <div class="benchmark-table" tabindex="0" role="region" aria-label="Binary size results">
    <table>
      <thead>
        <tr><th scope="col">Size (MiB)</th><th v-for="runtime in runtimes" :key="runtime" scope="col">{{ runtime }}</th></tr>
      </thead>
      <tbody>
        <tr v-for="result in benchmark.sizes" :key="result.name">
          <th scope="row">{{ result.title }}</th>
          <td v-for="(value, index) in result.values" :key="index">{{ value === null ? "Not measured" : value.toFixed(1) }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
