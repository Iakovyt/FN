// Shared types mirroring the serde structs on the Rust side
// (serde rename_all = "camelCase").

export interface ZapretConfig {
  strategyId: string;
  folderPath: string | null;
  gamingMode: boolean;
  autoUpdate: boolean;
  autoIpset: boolean;
  enabled: boolean;
}

export interface TgwsConfig {
  host: string;
  port: number;
  secret: string;
  enabled: boolean;
}

export interface AppConfig {
  zapret: ZapretConfig;
  tgws: TgwsConfig;
}

export interface StrategyInfo {
  id: string;
  name: string;
  /** True for the low-latency "gaming" variant. */
  gaming: boolean;
  /** Reserved compatibility flag; all regular picker entries are concrete. */
  auto: boolean;
}

export interface FolderSelection {
  folderPath: string;
  strategyId: string;
  strategies: StrategyInfo[];
}

export interface Stats {
  activeModules: number;
  trafficBytesPerSec: number;
  uptimeSecs: number;
}

export interface RuntimeStatus {
  zapretRunning: boolean;
  tgwsRunning: boolean;
  hydraScanRunning: boolean;
}

export type ModuleName = "zapret" | "tgws";

export interface ModuleStatus {
  module: ModuleName;
  running: boolean;
  /** Optional short detail, e.g. the strategy being probed. */
  detail?: string | null;
}

export interface LogLine {
  module: ModuleName;
  line: string;
}

export type ToastKind = "info" | "success" | "error";

export interface ToastPayload {
  kind: ToastKind;
  message: string;
}

/** Result of the install/bootstrap check for the zapret binaries. */
export interface InstallStatus {
  installed: boolean;
  /** Human-readable stage, surfaced while downloading. */
  stage: string;
}

// ---- Hydra ----------------------------------------------------------------
//
// The task spec sketched these events as one discriminated union
// (`HydraEvent = { type: 'strategy_switched', payload: ... } | ...`), but
// Tauri doesn't dispatch through a single channel like that — each event
// name is its own `listen()` subscription, the same way `onModuleStatus`/
// `onLogLine`/`onStats` above already work. So these are separate payload
// interfaces + separate listeners in api.ts, not a union type; the event
// *names* and payload *shapes* still match the spec exactly (including
// `pool_size` staying snake_case — that's the literal wire format the
// Rust side emits via `serde_json::json!`, not a struct with its own
// camelCase rename).

export interface ActiveStrategyInfo {
  id: string;
  name: string;
  score: number;
  lastTestedAt: number | null;
}

export type DiagnosticStatus = "ok" | "warn" | "fail";

export interface DiagnosticEntry {
  id: string;
  label: string;
  status: DiagnosticStatus;
  message: string;
  canFix: boolean;
}

export interface StrategySwitchedPayload {
  name: string;
  reason: string;
}

export interface BenchmarkStartedPayload {
  pool_size: number;
}

export interface BenchmarkProgressPayload {
  tested: number;
  total: number;
  current: string;
}

export interface BenchmarkExhaustedPayload {
  message: string;
}

export interface BenchmarkCancelledPayload {
  message: string;
}
