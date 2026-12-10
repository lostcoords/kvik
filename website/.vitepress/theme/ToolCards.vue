<script setup>
import { benchmark } from "../../benchmarks.mjs";

const hello = benchmark.cases.find((result) => result.name === "hello (JS)");
const compiled = benchmark.sizes.find((result) => result.name === "Compiled hello");

const tools = [
  {
    command: "kvik run app.ts",
    text: `Runs a JavaScript or TypeScript file. Hello world starts in ${hello.values[0][0].toFixed(1)} ms.`,
    link: "/docs/runtime",
    features: [
      "TypeScript without a build step",
      "Packages from node_modules, ESM and CommonJS",
      "fs, child_process, streams, and readline",
      "fetch and other Web APIs",
      "ES2026 additions",
      "kvik:tui for terminal apps",
    ],
  },
  {
    command: "kvik test",
    text: "Finds your test files and runs each one in its own process.",
    link: "/docs/cli#run-tests",
    features: [
      "test, describe, it, and hooks",
      "assert and assert/strict",
      "--test-name-pattern to pick tests",
      "Tests in TypeScript",
    ],
  },
  {
    command: "kvik compile app.ts",
    text: `Builds one executable that runs without kvik installed. Hello world is ${compiled.values[0].toFixed(1)} MiB.`,
    link: "/docs/cli#compile-a-tool",
    features: [
      "Imports from node_modules",
      "Imported JSON and text files",
      "--include for modules loaded at runtime",
      "Ad-hoc signature on macOS",
    ],
  },
];
</script>

<template>
  <div class="tool-cards">
    <a v-for="tool in tools" :key="tool.command" class="tool-card" :href="tool.link">
      <p class="tool-command"><span aria-hidden="true">$</span> {{ tool.command }}</p>
      <p class="tool-text">{{ tool.text }}</p>
      <ul>
        <li v-for="feature in tool.features" :key="feature">{{ feature }}</li>
      </ul>
    </a>
  </div>
</template>
