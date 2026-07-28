<script lang="ts">
  export let activeModules = 0;
  export let trafficBytesPerSec = 0;
  export let uptimeSecs = 0;

  function fmtTraffic(bps: number): string {
    if (bps <= 0) return "0 КБ/с";
    const units = ["Б/с", "КБ/с", "МБ/с", "ГБ/с"];
    let v = bps;
    let i = 0;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i++;
    }
    return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
  }

  function fmtUptime(secs: number): string {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = Math.floor(secs % 60);
    return h > 0
      ? `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`
      : `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  $: statusLabel = activeModules === 0
    ? "нет активных модулей"
    : activeModules === 1
      ? "1 модуль активен"
      : `${activeModules} модуля активны`;
</script>

<div class="stats">
  <div class="status-left">
    <span class="dot" class:on={activeModules > 0}></span>
    <span>{statusLabel}</span>
  </div>
  <div class="status-right">
    <span>↑↓ {fmtTraffic(trafficBytesPerSec)}</span>
    <span>{fmtUptime(uptimeSecs)}</span>
  </div>
</div>

<style>
  .stats {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex: 0 0 auto;
    padding: 8px 16px;
    border-bottom: 1px solid var(--fn-divider);
    color: var(--fn-text-muted);
    font-size: 11px;
  }
  .status-left,
  .status-right {
    display: flex;
    align-items: center;
  }
  .status-left {
    gap: 5px;
  }
  .status-right {
    gap: 12px;
    font-variant-numeric: tabular-nums;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #f0b23f;
  }
  .dot.on {
    background: #4ade80;
    box-shadow: 0 0 6px rgba(74, 222, 128, 0.5);
  }
</style>
