<script setup>
import { computed } from "vue";
import { runtimes } from "../../benchmarks.mjs";

const props = defineProps({
  title: { type: String, required: true },
  unit: { type: String, required: true },
  values: { type: Array, required: true },
});

const maximum = computed(() => Math.max(...props.values));
</script>

<template>
  <figure class="benchmark-chart">
    <figcaption>
      <strong>{{ props.title }}</strong>
      <span>{{ props.unit }} · lower is better</span>
    </figcaption>
    <ul :aria-label="props.title">
      <li v-for="(value, index) in props.values" :key="runtimes[index]" :class="{ kvik: index === 0 }">
        <div class="benchmark-label">
          <span>{{ runtimes[index] }}</span>
          <span class="benchmark-value">{{ value.toFixed(1) }} {{ props.unit }}</span>
        </div>
        <div class="benchmark-track" aria-hidden="true">
          <div class="benchmark-bar" :style="{ width: `${(value / maximum) * 100}%` }" />
        </div>
      </li>
    </ul>
  </figure>
</template>
