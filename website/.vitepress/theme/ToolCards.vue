<script setup>
import { benchmark } from "../../benchmarks.mjs";

const hello = benchmark.cases.find((result) => result.name === "hello (JS)");
const compiled = benchmark.sizes.find((result) => result.name === "Compiled hello");

const tools = [
  {
    name: "Runtime",
    claim: `Starts in ${hello.values[0][0].toFixed(1)} ms`,
    text: "Run JavaScript and TypeScript files directly.",
    command: "kvik run app.ts",
    link: "/docs/runtime",
    features: [
      "TypeScript, no build step",
      "Packages from node_modules: ESM and CommonJS",
      "fs, child_process, streams, readline",
      "fetch and Web APIs",
      "Modern JavaScript, with ES2026 additions",
      "kvik:tui for terminal apps",
    ],
  },
  {
    name: "Test runner",
    claim: "Built in",
    text: "Write tests with the test and assert modules you know.",
    command: "kvik test",
    link: "/docs/cli#run-tests",
    features: [
      "Finds test files",
      "One process per file",
      "test, describe, it, and hooks",
      "assert and assert/strict",
      "Filter tests by name",
      "TypeScript tests",
    ],
  },
  {
    name: "Compiler",
    claim: `From ${compiled.values[0].toFixed(1)} MiB`,
    text: "Ship your tool as one file. Nothing to install on the other end.",
    command: "kvik compile -o tool app.ts",
    link: "/docs/cli#compile-a-tool",
    features: [
      "One standalone executable",
      "Includes node_modules imports",
      "Includes JSON and text assets",
      "--include for modules loaded at runtime",
      "Ad-hoc code signature on macOS",
      "No source files needed",
    ],
  },
];
</script>

<template>
  <div class="tool-cards">
    <a v-for="tool in tools" :key="tool.name" class="tool-card" :href="tool.link">
      <p class="tool-name">{{ tool.name }}</p>
      <p class="tool-claim">{{ tool.claim }}</p>
      <p class="tool-text">{{ tool.text }}</p>
      <p class="tool-command"><span aria-hidden="true">$</span> <code>{{ tool.command }}</code></p>
      <ul>
        <li v-for="feature in tool.features" :key="feature">{{ feature }}</li>
      </ul>
    </a>
  </div>
</template>
