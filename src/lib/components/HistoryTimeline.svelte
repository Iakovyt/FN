<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "../api";
  import type { HistoryEntry } from "../types";

  export let limit = 20;

  let entries: HistoryEntry[] = [];
  let loading = true;
  let expanded = false;

  // Raw event codes written by the backend (strategy::record_history call
  // sites in benchmark.rs/watchdog.rs) — mapped to copy a person can read,
  // per the task spec ("не сырые enum-строки"). Falls back to the raw
  // code for anything not listed here instead of hiding it.
  const LABELS: Record<string, string> = {
    activated: "Активирована",
    benchmark_result: "Результат проверки",
    process_restarted: "Перезапущена после сбоя",
  };

  function label(event: string): string {
    return LABELS[event] ?? event;
  }

  function fmtTime(ts: number): string {
    return new Date(ts * 1000).toLocaleString("ru-RU", {
      day: "2-digit",
      month: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  export async function reload() {
    loading = true;
    try {
      entries = await api.getStrategyHistory(limit);
    } finally {
      loading = false;
    }
  }

  async function toggle() {
    expanded = !expanded;
    if (expanded) await reload();
  }

  /** Force the panel open — used by the tray's "История переключений" item. */
  export async function open() {
    expanded = true;
    await reload();
  }

  onMount(reload);
</script>

<div class="wrap">
  <button type="button" class="head" aria-expanded={expanded} on:click={toggle}>
    <span class="chev" class:open={expanded}>▸</span>
    <span>История переключений</span>
    <span class="count">{entries.length}</span>
  </button>
  {#if expanded}
    <div class="box">
      {#if loading}
        <div class="empty">— загрузка… —</div>
      {:else if entries.length === 0}
        <div class="empty">— пока нет записей —</div>
      {:else}
        {#each entries as e (e.id)}
          <div class="entry">
            <div class="entry-row">
              <span class="event">{label(e.event)}</span>
              <span class="time">{fmtTime(e.occurredAt)}</span>
            </div>
            <div class="strategy">{e.strategyName}</div>
            {#if e.detail}
              <div class="detail">{e.detail}</div>
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    background: var(--card);
    backdrop-filter: blur(10px);
    border: 0.5px solid var(--border);
    border-radius: 12px;
    padding: 4px 14px;
    margin-bottom: 10px;
  }
  .head {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    background: none;
    border: none;
    color: var(--text-2);
    font-size: 12px;
    font-weight: 600;
    padding: 10px 0;
    cursor: pointer;
  }
  .chev {
    display: inline-block;
    transition: transform 0.15s ease;
    font-size: 9px;
    color: var(--text-muted);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .count {
    margin-left: auto;
    background: rgba(127, 119, 221, 0.18);
    border-radius: 10px;
    padding: 1px 7px;
    font-size: 10px;
    font-weight: 400;
    color: var(--text-muted);
  }
  .box {
    max-height: 220px;
    overflow-y: auto;
    overscroll-behavior: contain;
    contain: content;
    padding-bottom: 10px;
  }
  .entry {
    padding: 7px 0;
    border-top: 0.5px solid var(--border-soft);
  }
  .entry:first-child {
    border-top: none;
  }
  .entry-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .event {
    color: var(--text);
    font-size: 11.5px;
    font-weight: 600;
  }
  .time {
    flex-shrink: 0;
    color: var(--text-muted);
    font-size: 10px;
  }
  .strategy {
    margin-top: 2px;
    color: var(--text-2);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    margin-top: 2px;
    color: var(--text-muted);
    font-size: 10px;
    font-family: "Cascadia Code", Consolas, monospace;
  }
  .empty {
    color: var(--text-muted);
    font-size: 11px;
    font-style: italic;
    padding: 6px 0 10px;
  }
</style>
