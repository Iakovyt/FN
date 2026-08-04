<script lang="ts">
  import { createEventDispatcher } from "svelte";
  import { Wifi, RefreshCw, AlertTriangle, X } from "lucide-svelte";
  import type { ActiveStrategyInfo } from "../types";

  export let strategy: ActiveStrategyInfo | null = null;
  export let busy = false;
  export let cancelling = false;
  export let error: string | null = null;

  const dispatch = createEventDispatcher<{ rescan: void; cancel: void }>();

</script>

<div class="card">
  <div class="card-head">
    <div class="card-head-left">
      <span class="icon"><Wifi size={15} strokeWidth={1.8} /></span>
      <span>Hydra</span>
    </div>
    <button
      class="rescan-btn"
      class:cancel={busy}
      type="button"
      disabled={cancelling}
      title={busy ? "Отменить подбор Hydra" : "Запустить автоподбор"}
      aria-label={busy ? "Отменить подбор Hydra" : "Запустить автоподбор"}
      on:click={() => dispatch(busy ? "cancel" : "rescan")}
    >
      {#if busy}
        <X size={14} strokeWidth={2.2} />
      {:else}
        <RefreshCw size={13} strokeWidth={2} />
      {/if}
    </button>
  </div>

  {#if busy}
    <div class="scan-state">{cancelling ? "Отмена подбора…" : "Идёт автоподбор стратегии…"}</div>
  {/if}

  {#if strategy}
    <div class="status">
      <div class="status-row">
        <span class="name">Последняя рабочая: {strategy.name}</span>
      </div>
    </div>
  {:else if !busy && !error}
    <div class="empty">Рабочая стратегия ещё не найдена — нажмите ↻.</div>
  {/if}

  {#if error}
    <div class="scan-error empty-error">
      <AlertTriangle size={12} strokeWidth={2} />
      <span>{error}{strategy ? "" : " Нажмите ↻, чтобы повторить."}</span>
    </div>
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
  .rescan-btn.cancel {
    color: var(--danger);
    background: rgba(224, 109, 122, 0.08);
  }
  .rescan-btn.cancel:hover:not(:disabled) {
    background: rgba(224, 109, 122, 0.16);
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
  .scan-state {
    margin-bottom: 5px;
    color: var(--fn-text-muted);
    font-size: 11.5px;
    font-style: italic;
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
