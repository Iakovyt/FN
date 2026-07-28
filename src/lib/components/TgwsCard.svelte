<script lang="ts">
  import { createEventDispatcher } from "svelte";
  import { RefreshCw, Send, Repeat2 } from "lucide-svelte";
  import Toggle from "./Toggle.svelte";
  import type { TgwsConfig } from "../types";

  export let config: TgwsConfig;
  export let running = false;
  export let busy = false;

  const dispatch = createEventDispatcher<{
    toggle: boolean;
    endpoint: { host: string; port: number };
    openTelegram: void;
    refreshSecret: void;
  }>();

  let host = config.host;
  let port = String(config.port);

  // Keep local fields in sync if the backing config changes elsewhere.
  $: host = config.host;
  $: port = String(config.port);

  $: portNum = parseInt(port, 10);
  $: portValid = Number.isInteger(portNum) && portNum > 0 && portNum <= 65535;
  $: hostValid = host.trim().length > 0;

  function commit() {
    if (!hostValid || !portValid) return;
    if (host.trim() === config.host && portNum === config.port) return;
    dispatch("endpoint", { host: host.trim(), port: portNum });
  }
</script>

<div class="card">
  <div class="card-head">
    <div class="card-head-left">
      <span class="icon"><Repeat2 size={15} strokeWidth={2} /></span>
      <span>TGWS Proxy</span>
    </div>
    <Toggle on={running} disabled={busy} on:change={(e) => dispatch("toggle", e.detail)} />
  </div>

  <label class="small" for="tgHost">Сервер</label>
  <input
    id="tgHost"
    type="text"
    bind:value={host}
    class:invalid={!hostValid}
    on:blur={commit}
    spellcheck="false"
    autocomplete="off"
  />

  <label class="small" for="tgPort">Порт</label>
  <input
    id="tgPort"
    type="text"
    inputmode="numeric"
    bind:value={port}
    class:invalid={!portValid}
    on:blur={commit}
    spellcheck="false"
    autocomplete="off"
  />

  <p class="status" class:on={running}>
    {#if running}
      {host}:{port} · активен
    {:else}
      остановлен
    {/if}
  </p>

  <div class="tg-actions">
    <button class="tg-btn" class:active={running} disabled={!hostValid || !portValid || busy} on:click={() => dispatch("openTelegram")}>
      <Send size={15} />
      Открыть в Telegram с прокси
    </button>
    <button
      class="refresh-btn"
      disabled={busy}
      title="Обновить secret"
      aria-label="Обновить secret"
      on:click={() => dispatch("refreshSecret")}
    >
      <RefreshCw size={15} class={busy ? "spinning" : ""} />
    </button>
  </div>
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
  input {
    width: 100%;
    background: var(--fn-input);
    border: 1px solid var(--fn-input-border);
    color: var(--fn-text);
    font-size: 12.5px;
    border-radius: 10px;
    padding: 9px 12px;
    outline: none;
  }
  input.invalid {
    border-color: rgba(224, 109, 122, 0.6);
  }
  .status {
    position: relative;
    color: var(--fn-text-muted);
    font-size: 11.5px;
    margin: 0;
    padding-left: 12px;
  }
  .status::before {
    content: "";
    position: absolute;
    left: 0;
    top: 5px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #7d7a8c;
  }
  .status.on {
    color: var(--fn-text-muted);
  }
  .status.on::before {
    background: #4ade80;
  }
  .tg-btn {
    flex: 1;
    background: var(--fn-card);
    border: none;
    color: var(--fn-text-faint);
    font-size: 12.5px;
    font-weight: 600;
    border-radius: 11px;
    padding: 11px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    cursor: pointer;
  }
  .tg-btn.active {
    background: linear-gradient(135deg, #15803d, #4ade80);
    color: #052e12;
    box-shadow: 0 8px 20px -6px rgba(74, 222, 128, 0.55);
  }
  .tg-btn:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .tg-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .tg-actions {
    display: flex;
    align-items: stretch;
    gap: 8px;
  }
  .refresh-btn {
    width: 44px;
    min-width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--fn-card-border);
    border-radius: 11px;
    background: var(--fn-card);
    color: var(--fn-text2);
    cursor: pointer;
  }
  .refresh-btn:hover:not(:disabled) {
    color: var(--fn-text);
    background: var(--fn-dropdown-hover-bg);
  }
  .refresh-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  :global(.spinning) {
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to { transform: rotate(360deg); }
  }
</style>
