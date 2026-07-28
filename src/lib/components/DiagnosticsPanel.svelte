<script lang="ts">
  import { onMount } from "svelte";
  import { CheckCircle2, AlertTriangle, XCircle, RefreshCw } from "lucide-svelte";
  import * as api from "../api";
  import { toasts } from "../stores";
  import type { DiagnosticEntry } from "../types";

  let entries: DiagnosticEntry[] = [];
  let loading = true;
  let expanded = false;
  let fixingId: string | null = null;

  function errText(e: unknown): string {
    if (typeof e === "string") return e;
    if (e && typeof e === "object" && "message" in e) return String((e as any).message);
    return String(e);
  }

  export async function reload() {
    loading = true;
    try {
      entries = await api.getDiagnostics();
    } catch (e) {
      toasts.error(`Диагностика: ${errText(e)}`);
    } finally {
      loading = false;
    }
  }

  async function toggle() {
    expanded = !expanded;
    if (expanded) await reload();
  }

  async function fix(entry: DiagnosticEntry) {
    if (fixingId) return;
    fixingId = entry.id;
    try {
      await api.runDiagnosticFix(entry.id);
      toasts.success(`Исправлено: ${entry.label}`);
      await reload();
    } catch (e) {
      toasts.error(`Не удалось исправить «${entry.label}»: ${errText(e)}`);
    } finally {
      fixingId = null;
    }
  }

  onMount(reload);
</script>

<div class="wrap">
  <div
    class="head"
    role="button"
    tabindex="0"
    aria-expanded={expanded}
    on:click={toggle}
    on:keydown={(event) => (event.key === "Enter" || event.key === " ") && (event.preventDefault(), toggle())}
  >
    <span class="chev" class:open={expanded}>▸</span>
    <span>Диагностика</span>
    {#if !loading && entries.some((e) => e.status !== "ok")}
      <span class="dot warn"></span>
    {/if}
    <button
      type="button"
      class="refresh-btn"
      class:busy={loading}
      title="Обновить"
      on:click|stopPropagation={reload}
    >
      <RefreshCw size={12} strokeWidth={2} />
    </button>
  </div>
  {#if expanded}
    <div class="box">
      {#if loading}
        <div class="empty">— проверка… —</div>
      {:else if entries.length === 0}
        <div class="empty">— нет данных —</div>
      {:else}
        {#each entries as entry (entry.id)}
          <div class="entry">
            <span class="status-icon" class:ok={entry.status === "ok"} class:warn={entry.status === "warn"} class:fail={entry.status === "fail"}>
              {#if entry.status === "ok"}
                <CheckCircle2 size={15} strokeWidth={2} />
              {:else if entry.status === "warn"}
                <AlertTriangle size={15} strokeWidth={2} />
              {:else}
                <XCircle size={15} strokeWidth={2} />
              {/if}
            </span>
            <div class="entry-body">
              <div class="entry-label">{entry.label}</div>
              <div class="entry-message">{entry.message}</div>
            </div>
            {#if entry.canFix}
              <button
                type="button"
                class="fix-btn"
                disabled={fixingId === entry.id}
                on:click={() => fix(entry)}
              >
                {fixingId === entry.id ? "…" : "Исправить"}
              </button>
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
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    border-radius: 16px;
    padding: 4px 14px;
  }
  .head {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fn-text2);
    font-size: 12px;
    font-weight: 600;
    padding: 10px 0;
    cursor: pointer;
  }
  .chev {
    display: inline-block;
    transition: transform 0.15s ease;
    font-size: 9px;
    color: var(--fn-text-muted);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .dot.warn {
    background: var(--danger);
    box-shadow: 0 0 5px var(--danger);
  }
  .refresh-btn {
    margin-left: auto;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 7px;
    background: var(--fn-card);
    border: none;
    color: var(--fn-icon);
    cursor: pointer;
  }
  .refresh-btn:hover {
    background: var(--fn-dropdown-hover-bg);
  }
  .refresh-btn.busy :global(svg) {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .box {
    padding-bottom: 10px;
  }
  .entry {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 0;
    border-top: 0.5px solid var(--border-soft);
  }
  .entry:first-child {
    border-top: none;
  }
  .status-icon {
    flex-shrink: 0;
    margin-top: 1px;
    display: inline-flex;
  }
  .status-icon.ok {
    color: var(--green);
  }
  .status-icon.warn {
    color: #e0b46d;
  }
  .status-icon.fail {
    color: var(--danger);
  }
  .entry-body {
    min-width: 0;
    flex: 1;
  }
  .entry-label {
    color: var(--text);
    font-size: 11.5px;
    font-weight: 600;
  }
  .entry-message {
    margin-top: 2px;
    color: var(--text-muted);
    font-size: 10.5px;
    line-height: 1.4;
  }
  .fix-btn {
    flex-shrink: 0;
    align-self: center;
    background: rgba(127, 119, 221, 0.18);
    border: 0.5px solid var(--border-input);
    color: var(--text-icon);
    font-size: 10.5px;
    font-weight: 600;
    border-radius: 7px;
    padding: 5px 9px;
    cursor: pointer;
  }
  .fix-btn:hover:not(:disabled) {
    background: rgba(127, 119, 221, 0.3);
  }
  .fix-btn:disabled {
    opacity: 0.55;
    cursor: wait;
  }
  .empty {
    color: var(--text-muted);
    font-size: 11px;
    font-style: italic;
    padding: 6px 0 10px;
  }
</style>
