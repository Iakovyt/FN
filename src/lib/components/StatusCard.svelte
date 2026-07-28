<script lang="ts">
  import { createEventDispatcher, onMount, onDestroy } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import { Wifi, RefreshCw, AlertTriangle } from "lucide-svelte";
  import * as api from "../api";
  import type { ActiveStrategyInfo } from "../types";

  export let strategy: ActiveStrategyInfo | null = null;
  export let busy = false;
  export let error: string | null = null;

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

</script>

<div class="card">
  <div class="card-head">
    <div class="card-head-left">
      <span class="icon"><Wifi size={15} strokeWidth={1.8} /></span>
      <span>Hydra</span>
    </div>
    <button
      class="rescan-btn"
      class:busy
      type="button"
      disabled={busy}
      title={busy ? "Идёт проверка стратегий" : "Запустить автоподбор"}
      aria-label={busy ? "Идёт проверка стратегий" : "Запустить автоподбор"}
      on:click={() => dispatch("rescan")}
    >
      <RefreshCw size={13} strokeWidth={2} />
    </button>
  </div>

  {#if strategy}
    <div class="status">
      <div class="status-row">
        <span class="name">{busy ? "Идёт автоподбор стратегии…" : `Активна стратегия: ${strategy.name}`}</span>
        {#if degraded}
          <span class="degraded-badge">
            <AlertTriangle size={11} strokeWidth={2} /> деградация
          </span>
        {/if}
      </div>
    </div>
    {#if error}
      <div class="scan-error">
        <AlertTriangle size={12} strokeWidth={2} />
        <span>{error}</span>
      </div>
    {/if}
  {:else if busy}
    <div class="empty">Идёт автоподбор стратегии…</div>
  {:else if error}
    <div class="scan-error empty-error">
      <AlertTriangle size={12} strokeWidth={2} />
      <span>{error} Нажмите ↻, чтобы повторить.</span>
    </div>
  {:else}
    <div class="empty">Стратегия ещё не выбрана — идёт автоподбор...</div>
  {/if}
</div>

<style>
  .card {
    position: relative;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    border-radius: 16px;
    padding: 14px 16px;
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  .card-head-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .card-head-left span:last-child {
    color: var(--fn-text);
    font-size: 13px;
    font-weight: 600;
  }
  .icon {
    font-size: 15px;
    color: var(--fn-accent-1);
    display: inline-flex;
  }
  .rescan-btn {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--fn-card);
    border: none;
    color: var(--fn-icon);
    cursor: pointer;
    transition: background 0.15s ease, transform 0.5s ease;
  }
  .rescan-btn:hover:not(:disabled) {
    background: var(--fn-dropdown-hover-bg);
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
    color: var(--fn-text);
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
  .empty {
    color: var(--fn-text-muted);
    font-size: 11.5px;
    font-style: italic;
    line-height: 1.5;
  }
  .scan-error {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin-top: 8px;
    color: var(--danger);
    font-size: 10.5px;
    line-height: 1.35;
  }
  .scan-error :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }
  .empty-error {
    margin-top: 0;
    font-style: normal;
  }
</style>
