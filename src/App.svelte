<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import {
    ArrowLeft,
    Minus,
    Settings,
    Shield,
    X,
  } from "lucide-svelte";
  import ZapretCard from "./lib/components/ZapretCard.svelte";
  import TgwsCard from "./lib/components/TgwsCard.svelte";
  import AutostartRow from "./lib/components/AutostartRow.svelte";
  import StatsBar from "./lib/components/StatsBar.svelte";
  import StatusCard from "./lib/components/StatusCard.svelte";
  import BenchmarkProgress from "./lib/components/BenchmarkProgress.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import { toasts, appStart } from "./lib/stores";
  import { THEMES, THEME_KEYS, themeToCssVars, type ThemeKey } from "./lib/theme";
  import * as api from "./lib/api";
  import type { AppConfig, StrategyInfo, Stats, ActiveStrategyInfo } from "./lib/types";

  let screen: "main" | "settings" = "main";
  const THEME_STORAGE_KEY = "fn.theme";

  function loadTheme(): ThemeKey {
    if (typeof window === "undefined") return "green";
    try {
      const saved = window.localStorage.getItem(THEME_STORAGE_KEY) as ThemeKey | null;
      return saved && THEME_KEYS.includes(saved) ? saved : "green";
    } catch {
      return "green";
    }
  }

  function selectTheme(key: ThemeKey) {
    themeKey = key;
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, key);
    } catch {
      // The selected theme still applies for this session if storage is unavailable.
    }
  }

  let themeKey: ThemeKey = loadTheme();
  $: theme = THEMES[themeKey];
  $: cssVars = themeToCssVars(theme);

  let config: AppConfig = {
    zapret: { strategyId: "bat:general.bat", folderPath: null, gamingMode: false, autoUpdate: true, autoIpset: true, enabled: false },
    tgws: { host: "127.0.0.1", port: 2222, secret: "", enabled: false },
  };
  let strategies: StrategyInfo[] = [
    { id: "bat:general.bat", name: "general", gaming: false, auto: false },
  ];
  let zapretRunning = false;
  let tgwsRunning = false;
  let zapretBusy = false;
  let tgwsBusy = false;
  let autostartEnabled = false;
  let autostartBusy = false;
  let zapretLogs: string[] = [];
  let tgwsLogs: string[] = [];
  let stats: Stats = { activeModules: 0, trafficBytesPerSec: 0, uptimeSecs: 0 };
  let lastWorkingStrategy: ActiveStrategyInfo | null = null;
  let rescanBusy = false;
  let hydraCancelBusy = false;
  let hydraError: string | null = null;

  const MAX_LOG = 20;
  const unlisteners: UnlistenFn[] = [];
  let uptimeTimer: ReturnType<typeof setInterval>;
  const appWindow =
    typeof window !== "undefined" && "__TAURI_INTERNALS__" in window
      ? getCurrentWindow()
      : null;

  function errText(e: unknown): string {
    if (typeof e === "string") return e;
    if (e && typeof e === "object" && "message" in e) return String((e as any).message);
    return String(e);
  }

  onMount(async () => {
    try {
      config = await api.getConfig();
    } catch (e) {
      toasts.error(`Не удалось загрузить конфиг: ${errText(e)}`);
    }
    try {
      autostartEnabled = await api.getAutostart();
    } catch (e) {
      toasts.error(`Автозапуск: ${errText(e)}`);
    }

    unlisteners.push(
      await api.onModuleStatus((s) => {
        if (s.module === "zapret") zapretRunning = s.running;
        else tgwsRunning = s.running;
      }),
      await api.onLogLine((l) => {
        if (l.module === "zapret") zapretLogs = [...zapretLogs, l.line].slice(-MAX_LOG);
        else tgwsLogs = [...tgwsLogs, l.line].slice(-MAX_LOG);
      }),
      await api.onStats((s) => (stats = s)),
      await api.onToast((t) => toasts.fromPayload(t)),
      await api.onStrategySwitched((p) => {
        rescanBusy = false;
        hydraCancelBusy = false;
        hydraError = null;
        zapretRunning = true;
        toasts.success(`Hydra: активирована «${p.name}»`);
        refreshLastWorkingStrategy();
      }),
      await api.onBenchmarkStarted(() => {
        rescanBusy = true;
        hydraError = null;
      }),
      await api.onBenchmarkProgress(() => {
        rescanBusy = true;
        hydraError = null;
      }),
      await api.onBenchmarkExhausted((p) => {
        rescanBusy = false;
        hydraCancelBusy = false;
        hydraError = p.message;
      }),
      await api.onBenchmarkCancelled((p) => {
        hydraError = null;
        toasts.info(p.message);
      }),
    );

    api.getRuntimeStatus().then((status) => {
      zapretRunning = status.zapretRunning;
      tgwsRunning = status.tgwsRunning;
      rescanBusy = status.hydraScanRunning;
    }).catch((e) => toasts.error(`Статус модулей: ${errText(e)}`));
    api.getLastWorkingStrategy().then((s) => (lastWorkingStrategy = s)).catch((e) => toasts.error(`Hydra: ${errText(e)}`));
    const [savedZapretLogs, savedTgwsLogs] = await Promise.all([api.getLogs("zapret"), api.getLogs("tgws")]);
    zapretLogs = savedZapretLogs.slice(-MAX_LOG);
    tgwsLogs = savedTgwsLogs.slice(-MAX_LOG);
    // Wait until the bundled Zapret copy is fully prepared before validating
    // the persisted strategy. Otherwise a partial startup list can replace a
    // perfectly valid saved choice with its first item.
    try {
      const st = await api.ensureZapretInstalled();
      if (!st.installed) toasts.info(st.stage);
    } catch (e) {
      toasts.error(`Установка zapret: ${errText(e)}`);
    }
    try {
      const available = await api.listStrategies();
      strategies = available;
      if (available.length > 0 && !available.some((strategy) => strategy.id === config.zapret.strategyId)) {
        config.zapret.strategyId = available[0].id;
        config = config;
        await api.setStrategy(available[0].id);
      }
    } catch (e) {
      toasts.error(`Стратегии: ${errText(e)}`);
    }

    uptimeTimer = setInterval(() => {
      const local = Math.floor((Date.now() - appStart) / 1000);
      if (local > stats.uptimeSecs) stats = { ...stats, uptimeSecs: local };
    }, 1000);
  });

  onDestroy(() => {
    unlisteners.forEach((u) => u());
    clearInterval(uptimeTimer);
  });

  async function refreshLastWorkingStrategy() {
    try {
      lastWorkingStrategy = await api.getLastWorkingStrategy();
    } catch (e) {
      toasts.error(`Hydra: ${errText(e)}`);
    }
  }

  async function rescan() {
    if (rescanBusy) return;
    rescanBusy = true;
    hydraError = null;
    try {
      await api.triggerRescan();
      await refreshLastWorkingStrategy();
    } catch (e) {
      hydraError = errText(e);
      toasts.error(`Автоподбор: ${hydraError}`);
    } finally {
      rescanBusy = false;
      hydraCancelBusy = false;
    }
  }

  async function cancelHydra() {
    if (!rescanBusy || hydraCancelBusy) return;
    hydraCancelBusy = true;
    try {
      await api.cancelHydraScan();
    } catch (e) {
      hydraCancelBusy = false;
      toasts.error(`Отмена Hydra: ${errText(e)}`);
    }
  }

  async function toggleZapret(on: boolean) {
    zapretBusy = true;
    try {
      if (on) {
        await api.zapretStart(config.zapret.strategyId);
        zapretRunning = true;
        toasts.success("Запрет запущен");
      } else {
        await api.zapretStop();
        zapretRunning = false;
        toasts.info("Запрет остановлен");
      }
      config.zapret.enabled = on;
    } catch (e) {
      toasts.error(errText(e));
      if (on) zapretRunning = false;
    } finally {
      zapretBusy = false;
    }
  }

  async function changeStrategy(id: string) {
    const previousId = config.zapret.strategyId;
    let strategySaved = false;
    config.zapret.strategyId = id;
    config = config;
    try {
      await api.setStrategy(id);
      strategySaved = true;
      if (zapretRunning) {
        zapretBusy = true;
        await api.zapretStart(id);
        toasts.success("Стратегия применена");
      }
    } catch (e) {
      if (!strategySaved) {
        config.zapret.strategyId = previousId;
        config = config;
      }
      toasts.error(errText(e));
    } finally {
      zapretBusy = false;
    }
  }

  async function setGaming(on: boolean) {
    config.zapret.gamingMode = on;
    config = config;
    try {
      await api.setGamingMode(on);
    } catch (e) {
      toasts.error(errText(e));
      config.zapret.gamingMode = !on;
      config = config;
    }
  }

  async function setAutoUpdate(on: boolean) {
    config.zapret.autoUpdate = on;
    config = config;
    try {
      await api.setAutoUpdate(on);
    } catch (e) {
      toasts.error(errText(e));
      config.zapret.autoUpdate = !on;
      config = config;
    }
  }

  async function setAutoIpset(on: boolean) {
    config.zapret.autoIpset = on;
    config = config;
    try {
      await api.setAutoIpset(on);
    } catch (e) {
      toasts.error(errText(e));
      config.zapret.autoIpset = !on;
      config = config;
    }
  }

  async function addZapretEntry(entry: string) {
    if (zapretBusy) return;
    zapretBusy = true;
    try {
      const target = await api.addZapretEntry(entry);
      toasts.success(`Добавлено в ${target}: ${entry}`);
    } catch (e) {
      toasts.error(errText(e));
    } finally {
      zapretBusy = false;
    }
  }

  async function toggleTgws(on: boolean) {
    tgwsBusy = true;
    try {
      if (on) {
        await api.tgwsStart();
        tgwsRunning = true;
        toasts.success("TGWS запущен");
      } else {
        await api.tgwsStop();
        tgwsRunning = false;
        toasts.info("TGWS остановлен");
      }
      config.tgws.enabled = on;
    } catch (e) {
      toasts.error(errText(e));
    } finally {
      tgwsBusy = false;
    }
  }

  async function setEndpoint(host: string, port: number) {
    config.tgws.host = host;
    config.tgws.port = port;
    config = config;
    try {
      await api.setTgwsEndpoint(host, port);
      if (tgwsRunning) toasts.info("Прокси перезапущен с новыми параметрами");
    } catch (e) {
      toasts.error(errText(e));
    }
  }

  async function openTelegram() {
    try {
      await api.openTelegramProxy();
    } catch (e) {
      toasts.error(errText(e));
    }
  }

  async function refreshTgwsSecret() {
    tgwsBusy = true;
    try {
      config.tgws.secret = await api.refreshTgwsSecret();
      config = config;
      toasts.success("Secret обновлён");
    } catch (e) {
      toasts.error(errText(e));
    } finally {
      tgwsBusy = false;
    }
  }

  async function toggleAutostart(enabled: boolean) {
    autostartBusy = true;
    try {
      await api.setAutostart(enabled);
      autostartEnabled = enabled;
      enabled ? toasts.success("Автозапуск включён") : toasts.info("Автозапуск отключён");
    } catch (e) {
      toasts.error(errText(e));
    } finally {
      autostartBusy = false;
    }
  }
</script>

<main class="fn-page">
  <section class="fn-window fn-window-bg {themeKey}" style={cssVars}>
    <header class="fn-titlebar" data-tauri-drag-region>
      <div class="fn-brand" data-tauri-drag-region>
        <span class="fn-brand-icon"><Shield size={13} strokeWidth={2} /></span>
        <span class="fn-brand-name">FN</span>
      </div>
      <div class="fn-titlebar-actions">
        <button class="fn-icon-btn" class:active={screen === "settings"} title="Настройки" on:click={() => (screen = "settings")}><Settings size={15} strokeWidth={1.8} /></button>
        <button class="fn-icon-btn" title="Свернуть" on:click={() => appWindow?.minimize()}><Minus size={14} strokeWidth={2} /></button>
        <button class="fn-icon-btn close" title="Свернуть в трей" on:click={() => appWindow?.hide()}><X size={14} strokeWidth={2} /></button>
      </div>
    </header>

    {#if screen === "main"}
      <StatsBar
        activeModules={stats.activeModules}
        trafficBytesPerSec={stats.trafficBytesPerSec}
        uptimeSecs={stats.uptimeSecs}
      />
    {/if}

    <div class="fn-scroll-area {theme.scrollClass}">
      {#if screen === "main"}
        <ZapretCard
          config={config.zapret}
          {strategies}
          lastWorkingStrategyName={lastWorkingStrategy?.name ?? null}
          running={zapretRunning}
          busy={zapretBusy || rescanBusy}
          logs={zapretLogs}
          on:toggle={(e) => toggleZapret(e.detail)}
          on:strategy={(e) => changeStrategy(e.detail)}
          on:gaming={(e) => setGaming(e.detail)}
          on:autoUpdate={(e) => setAutoUpdate(e.detail)}
          on:autoIpset={(e) => setAutoIpset(e.detail)}
          on:addEntry={(e) => addZapretEntry(e.detail)}
        />
        <TgwsCard
          config={config.tgws}
          running={tgwsRunning}
          busy={tgwsBusy}
          on:toggle={(e) => toggleTgws(e.detail)}
          on:endpoint={(e) => setEndpoint(e.detail.host, e.detail.port)}
          on:openTelegram={openTelegram}
          on:refreshSecret={refreshTgwsSecret}
        />
      {:else}
        <div class="settings-header">
          <button class="back-btn" title="Назад" on:click={() => (screen = "main")}><ArrowLeft size={15} strokeWidth={2} /></button>
          <span>Настройки</span>
        </div>

        <section class="settings-card">
          <span class="section-label">Тема</span>
          <div class="theme-row">
            {#each THEME_KEYS as key}
              <button class:active={key === themeKey} on:click={() => selectTheme(key)}>{THEMES[key].label}</button>
            {/each}
          </div>
        </section>

        <StatusCard
          strategy={lastWorkingStrategy}
          busy={rescanBusy}
          cancelling={hydraCancelBusy}
          error={hydraError}
          on:rescan={rescan}
          on:cancel={cancelHydra}
        />
        <BenchmarkProgress />

        <AutostartRow enabled={autostartEnabled} busy={autostartBusy} on:change={(e) => toggleAutostart(e.detail)} />

        <section class="settings-card paths">
          <span class="section-label">Данные приложения</span>
          <code>%APPDATA%\FN\config.json</code><small>настройки и TGWS secret</small>
          <code>%APPDATA%\FN\zapret</code><small>стратегии и списки Запрета</small>
          <code>%APPDATA%\FN\tgws</code><small>headless TGWS Proxy</small>
        </section>

        <section class="settings-card about">
          <strong>О приложении</strong>
          <span>FN 0.5.10 · Tauri + Rust + Svelte</span>
          <small>Использует Zapret 1.10.0 и TGWS Proxy от Flowseal, WinDivert, Microsoft Visual C++ Runtime и WebView2.</small>
        </section>

      {/if}
    </div>
    <Toasts />
  </section>
</main>

<style>
  .fn-page {
    width: 100%;
    height: 100vh;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    font-family: "Golos Text", "Segoe UI", sans-serif;
    transition: background 0.3s ease;
  }
  .fn-window {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background-image: var(--fn-window-bg);
    border: 1px solid var(--fn-window-border);
    border-radius: 22px;
    clip-path: inset(0 round 22px);
    transform: translateZ(0);
    isolation: isolate;
    backface-visibility: hidden;
    color: var(--fn-text);
  }
  .fn-titlebar {
    height: 46px;
    flex: 0 0 46px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 10px 0 14px;
    border-bottom: 1px solid var(--fn-divider);
    user-select: none;
  }
  .fn-brand {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .fn-brand-icon {
    width: 24px;
    height: 24px;
    border-radius: 7px;
    background: var(--fn-accent-grad);
    color: #fff;
    display: grid;
    place-items: center;
  }
  .fn-brand-name {
    font-family: "Unbounded", "Segoe UI", sans-serif;
    font-weight: 700;
    font-size: 14px;
    letter-spacing: 0.2px;
  }
  .fn-titlebar-actions {
    display: flex;
    gap: 2px;
  }
  .fn-icon-btn,
  .back-btn {
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 7px;
    display: grid;
    place-items: center;
    color: var(--fn-icon);
    background: transparent;
    cursor: pointer;
  }
  .fn-icon-btn:hover,
  .fn-icon-btn.active,
  .back-btn:hover {
    background: var(--fn-icon-hover-bg);
    color: var(--fn-text);
  }
  .fn-icon-btn.close:hover {
    background: rgba(244, 63, 94, 0.18);
    color: #fb7185;
  }
  .fn-icon-btn:focus-visible,
  .back-btn:focus-visible {
    outline: none;
  }
  .fn-scroll-area {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 14px 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overscroll-behavior: contain;
  }
  .settings-header {
    display: flex;
    align-items: center;
    gap: 8px;
    font-family: "Unbounded", "Segoe UI", sans-serif;
    font-weight: 700;
    font-size: 15px;
  }
  .settings-card {
    border-radius: 16px;
    background: var(--fn-card);
    border: 1px solid var(--fn-card-border);
    padding: 14px 16px;
  }
  .section-label {
    display: block;
    margin-bottom: 10px;
    color: var(--fn-text-muted);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .theme-row {
    display: flex;
    gap: 6px;
  }
  .theme-row button {
    flex: 1;
    padding: 8px 6px;
    border-radius: 8px;
    border: 1px solid var(--fn-input-border);
    background: var(--fn-input);
    color: var(--fn-text2);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
  }
  .theme-row button.active {
    background: var(--fn-accent-grad);
    color: #052e12;
    border-color: transparent;
    font-weight: 700;
  }
  .paths {
    display: flex;
    flex-direction: column;
  }
  .paths code {
    color: var(--fn-text2);
    font-size: 11.5px;
  }
  .paths small {
    color: var(--fn-text-muted);
    font-size: 11px;
    margin: 2px 0 10px;
  }
  .paths small:last-child {
    margin-bottom: 0;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 7px;
    font-size: 13px;
  }
  .about span {
    color: var(--fn-text-muted);
    font-size: 11.5px;
  }
  .about small {
    color: var(--fn-text-faint);
    font-size: 11px;
    line-height: 1.5;
  }
</style>
