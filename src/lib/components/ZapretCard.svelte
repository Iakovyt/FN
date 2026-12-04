<script lang="ts">
  import { createEventDispatcher } from "svelte";
  import Toggle from "./Toggle.svelte";
  import LogPanel from "./LogPanel.svelte";
  import { ClipboardList, Gamepad2, RefreshCw, Shield, Plus } from "lucide-svelte";
  import type { StrategyInfo, ZapretConfig } from "../types";
  import { normalizeZapretEntry } from "../validation";

  export let config: ZapretConfig;
  export let strategies: StrategyInfo[] = [];
  export let running = false;
  export let busy = false;
  export let logs: string[] = [];
  export let lastWorkingStrategyName: string | null = null;

  const dispatch = createEventDispatcher<{
    toggle: boolean;
    strategy: string;
    gaming: boolean;
    autoUpdate: boolean;
    autoIpset: boolean;
    addEntry: string;
  }>();

  let entryValue = "";
  $: normalizedEntry = normalizeZapretEntry(entryValue);
  $: entryValid = entryValue.trim().length === 0 || normalizedEntry !== null;

  function onStrategyChange(e: Event) {
    dispatch("strategy", (e.currentTarget as HTMLSelectElement).value);
  }

  function isLastWorkingStrategy(name: string): boolean {
    return lastWorkingStrategyName !== null
      && name.toLocaleLowerCase() === lastWorkingStrategyName.toLocaleLowerCase();
  }

  function submitEntry() {
    if (!normalizedEntry) return;
    dispatch("addEntry", normalizedEntry);
    entryValue = "";
  }

  function onEntryKeydown(event: KeyboardEvent) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    event.stopPropagation();
    submitEntry();
  }
</script>

<div class="card">
  <div class="card-head">
    <div class="card-head-left">
      <span class="icon"><Shield size={15} strokeWidth={2} /></span>
      <span>Запрет</span>
    </div>
    <Toggle on={running} disabled={busy} on:change={(e) => dispatch("toggle", e.detail)} />
  </div>

  <label class="small" for="strategy">Стратегия обхода</label>
  <select
    id="strategy"
    value={config.strategyId}
    disabled={busy}
    on:change={onStrategyChange}
  >
    {#each strategies as s}
      <option value={s.id}>{s.name}{isLastWorkingStrategy(s.name) ? " — последняя рабочая" : ""}</option>
    {/each}
  </select>

  <div class="row">
    <span><Gamepad2 size={14} strokeWidth={1.8} /> Игровой режим</span>
    <Toggle on={config.gamingMode} on:change={(e) => dispatch("gaming", e.detail)} />
  </div>
  <div class="row">
    <span><RefreshCw size={14} strokeWidth={1.8} /> Автообновление компонентов</span>
    <Toggle on={config.autoUpdate} on:change={(e) => dispatch("autoUpdate", e.detail)} />
  </div>
  <div class="row">
    <span><ClipboardList size={14} strokeWidth={1.8} /> Автодобавление IPset</span>
    <Toggle on={config.autoIpset} on:change={(e) => dispatch("autoIpset", e.detail)} />
  </div>

  <div class="ipset-row" class:invalid={!entryValid}>
    <input
      type="text"
      placeholder="Домен или IP / подсеть"
      bind:value={entryValue}
      on:keydown={onEntryKeydown}
      on:click|stopPropagation
      on:pointerdown|stopPropagation
      spellcheck="false"
      autocomplete="off"
      maxlength="253"
    />
    <button
      type="button"
      class="add-btn"
      title="Добавить в список обхода"
      disabled={!entryValue.trim() || !entryValid || busy}
      on:click={submitEntry}
    >
      <Plus size={14} strokeWidth={2} />
    </button>
  </div>

  <LogPanel lines={logs} title="Лог процесса" />
</div>

<style>
  .card {
    position: relative;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    border-radius: 16px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    transition: border-color 0.2s ease, transform 0.2s ease;
  }
  .card:hover {
    border-color: rgba(74, 222, 128, 0.32);
    transform: translateY(-1px);
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .card-head-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .card-head-left span:last-child {
    color: var(--fn-text);
    font-family: "Unbounded", "Segoe UI", sans-serif;
    font-size: 13.5px;
    font-weight: 600;
  }
  .icon {
    display: inline-flex;
    color: var(--fn-accent-1);
  }
  .small {
    color: var(--fn-text-muted);
    font-size: 11px;
    display: block;
    margin-bottom: -6px;
  }
  select {
    width: 100%;
    background: var(--fn-input);
    border: 1px solid var(--fn-input-border);
    color: var(--fn-text2);
    font-size: 12.5px;
    border-radius: 10px;
    padding: 9px 12px;
    appearance: none;
    outline: none;
    cursor: pointer;
    color-scheme: inherit;
  }
  select option {
    background: var(--fn-dropdown-bg);
    color: var(--fn-text);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .row span {
    color: var(--fn-text2);
    font-size: 12.5px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ipset-row {
    display: flex;
    gap: 8px;
  }
  .ipset-row input {
    flex: 1;
    min-width: 0;
    background: var(--fn-input);
    border: 1px solid var(--fn-input-border);
    color: var(--fn-text);
    font-size: 12.5px;
    border-radius: 10px;
    padding: 9px 12px;
    outline: none;
  }
  .ipset-row.invalid input {
    border-color: rgba(224, 109, 122, 0.6);
  }
  .add-btn {
    flex-shrink: 0;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 10px;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    color: var(--fn-text2);
    cursor: pointer;
  }
  .add-btn:hover:not(:disabled) {
    background: var(--fn-dropdown-hover-bg);
  }
  .add-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
</style>
