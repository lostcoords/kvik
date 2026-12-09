<script setup>
import { computed } from "vue";
import { metrics, runtimes } from "../../benchmarks.mjs";

const props = defineProps({
  workload: { type: String, required: true },
  title: { type: String, required: true },
  metric: { type: String, required: true },
  values: { type: Array, required: true },
  lead: { type: Boolean, default: false },
});

const maximum = computed(() => Math.max(...props.values.filter((value) => value !== null)));
const measurement = computed(() => metrics[props.metric]);
</script>

<template>
  <figure class="benchmark-chart" :data-metric="props.metric" :data-workload="props.workload">
    <figcaption>
      <strong>{{ props.title }}</strong>
      <span>{{ measurement.label }} · {{ measurement.unit }} · lower is better</span>
    </figcaption>
    <p v-if="props.lead" class="benchmark-lead">
      {{ props.values[0].toFixed(1) }} <span>{{ measurement.unit }}</span>
    </p>
    <ul :aria-label="props.title">
      <li v-for="(value, index) in props.values" :key="runtimes[index]" :class="{ kvik: index === 0 }">
        <div class="benchmark-label">
          <span>{{ runtimes[index] }}</span>
          <span class="benchmark-value">{{ value === null ? "Not measured" : `${value.toFixed(1)} ${measurement.unit}` }}</span>
        </div>
        <div class="benchmark-track" aria-hidden="true">
          <div v-if="value !== null" class="benchmark-bar" :style="{ width: `${(value / maximum) * 100}%` }" />
        </div>
      </li>
    </ul>
  </figure>
</template>
