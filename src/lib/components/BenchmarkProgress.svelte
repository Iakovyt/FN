<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import * as api from "../api";

  let visible = false;
  let total = 0;
  let tested = 0;
  let current = "";
  let hideTimer: ReturnType<typeof setTimeout>;
  const unlisteners: UnlistenFn[] = [];

  $: pct = total > 0 ? Math.min(100, Math.round((tested / total) * 100)) : 0;

  function scheduleHide() {
    tested = total;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => (visible = false), 1500);
  }

  onMount(async () => {
    unlisteners.push(
      await api.onBenchmarkStarted((p) => {
        clearTimeout(hideTimer);
        visible = true;
        total = p.pool_size;
        tested = 0;
        current = "";
      }),
      await api.onBenchmarkProgress((p) => {
        clearTimeout(hideTimer);
        visible = true;
        total = p.total;
        tested = p.tested;
        current = p.current;
      }),
      await api.onBenchmarkExhausted(scheduleHide),
      await api.onBenchmarkCancelled(scheduleHide),
      await api.onStrategySwitched(scheduleHide),
    );
  });

  onDestroy(() => {
    unlisteners.forEach((u) => u());
    clearTimeout(hideTimer);
  });
</script>

{#if visible}
  <div class="bench">
    <div class="bench-head">
      <span>Подбор стратегии…</span>
      <span class="count">{tested}/{total}</span>
    </div>
    <div class="bar-track">
      <div class="bar-fill" style="width: {pct}%"></div>
    </div>
    {#if current}
      <div class="current">проверяется: {current}</div>
    {/if}
  </div>
{/if}

<style>
  .bench {
    position: relative;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    border-radius: 16px;
    padding: 10px 14px;
  }
  .bench-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--fn-text2);
    font-size: 11.5px;
    margin-bottom: 6px;
  }
  .count {
    background: rgba(74, 222, 128, 0.12);
    border-radius: 10px;
    padding: 1px 7px;
    font-size: 10px;
    color: var(--fn-text-muted);
  }
  .bar-track {
    height: 5px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.07);
    overflow: hidden;
  }
  .bar-fill {
    height: 100%;
    border-radius: 3px;
    background: var(--fn-accent-grad);
    transition: width 0.25s ease;
  }
  .current {
    margin-top: 6px;
    color: var(--fn-text-muted);
    font-size: 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
