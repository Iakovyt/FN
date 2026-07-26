<script lang="ts">
  import { createEventDispatcher, onMount, onDestroy } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import { RadioTower, RefreshCw, AlertTriangle } from "lucide-svelte";
  import * as api from "../api";
  import type { ActiveStrategyInfo } from "../types";

  export let strategy: ActiveStrategyInfo | null = null;
  export let busy = false;

  const dispatch = createEventDispatcher<{ rescan: void }>();

  let degraded = false;
  const unlisteners: UnlistenFn[] = [];

  onMount(async () => {
    unlisteners.push(
      await api.onStrategySwitched(() => {
        degraded = false;
      }),
      await api.onStrategyDegraded(() => {
        degraded = true;
      }),
    );
  });

  onDestroy(() => unlisteners.forEach((u) => u()));

  function fmtScore(score: number): string {
    return `${Math.round(score * 100)}%`;
  }

  function fmtLastTested(ts: number | null): string {
    if (ts === null) return "ещё не проверялась";
    const diffSecs = Math.max(0, Math.floor(Date.now() / 1000 - ts));
    if (diffSecs < 60) return "только что";
    if (diffSecs < 3600) return `${Math.floor(diffSecs / 60)} мин назад`;
    if (diffSecs < 86400) return `${Math.floor(diffSecs / 3600)} ч назад`;
    return `${Math.floor(diffSecs / 86400)} дн назад`;
  }
</script>

<div class="card">
  <div class="card-head">
    <div class="card-head-left">
      <span class="icon"><RadioTower size={15} strokeWidth={1.8} /></span>
      <span>Hydra</span>
    </div>
    <button
      class="rescan-btn"
      class:busy
      type="button"
      disabled={busy}
      title="Пересканировать стратегии"
      on:click={() => dispatch("rescan")}
    >
      <RefreshCw size={13} strokeWidth={2} />
    </button>
  </div>

  {#if strategy}
    <div class="status">
      <div class="status-row">
        <span class="name">{strategy.name}</span>
        {#if degraded}
          <span class="degraded-badge">
            <AlertTriangle size={11} strokeWidth={2} /> деградация
          </span>
        {/if}
      </div>
      <div class="meta-row">
        <span class="score">Оценка: <strong>{fmtScore(strategy.score)}</strong></span>
        <span class="tested">{fmtLastTested(strategy.lastTestedAt)}</span>
      </div>
    </div>
  {:else}
    <div class="empty">Стратегия ещё не выбрана — идёт автоподбор…</div>
  {/if}
</div>

<style>
  .card {
    position: relative;
    background: var(--card);
    backdrop-filter: blur(10px);
    border: 0.5px solid var(--border);
    border-radius: 12px;
    padding: 14px;
    margin-bottom: 10px;
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
  }
  .card-head-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .card-head-left span:last-child {
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .icon {
    font-size: 15px;
    color: var(--text-icon);
    display: inline-flex;
  }
  .rescan-btn {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: rgba(127, 119, 221, 0.14);
    border: 0.5px solid var(--border-input);
    color: var(--text-icon);
    cursor: pointer;
    transition: background 0.15s ease, transform 0.5s ease;
  }
  .rescan-btn:hover:not(:disabled) {
    background: rgba(127, 119, 221, 0.28);
  }
  .rescan-btn:disabled {
    opacity: 0.55;
    cursor: wait;
  }
  .rescan-btn.busy :global(svg) {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .name {
    color: var(--text);
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .degraded-badge {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    background: rgba(224, 109, 122, 0.15);
    border: 0.5px solid rgba(224, 109, 122, 0.35);
    color: var(--danger);
    font-size: 10px;
    padding: 2px 7px;
    border-radius: 20px;
  }
  .meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 6px;
    color: var(--text-muted);
    font-size: 11px;
  }
  .meta-row .score strong {
    color: var(--text-2);
  }
  .empty {
    color: var(--text-muted);
    font-size: 11.5px;
    font-style: italic;
  }
</style>
