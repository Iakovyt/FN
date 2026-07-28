<script lang="ts">
  import { createEventDispatcher } from "svelte";
  import Toggle from "./Toggle.svelte";

  export let enabled = false;
  export let busy = false;

  const dispatch = createEventDispatcher<{ change: boolean }>();
</script>

<div class="autostart-row">
  <div class="head">
    <span class="title">Автозапуск с Windows</span>
    <Toggle on={enabled} disabled={busy} on:change={(event) => dispatch("change", event.detail)} />
  </div>
  <div class="desc">Создаёт задачу в Планировщике заданий. FN запускается скрытым в трее через 10 секунд после входа и восстанавливает активные модули.</div>
</div>

<style>
  .autostart-row {
    border-radius: 16px;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fn-text);
    font-size: 13px;
    font-weight: 600;
  }
  .desc {
    color: var(--fn-text-muted);
    font-size: 11.5px;
    line-height: 1.5;
  }
</style>
