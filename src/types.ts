import { invoke } from "@tauri-apps/api/core";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ColorGamutInfo {
  srgbCoverage: number;
  dciP3Coverage: number;
  adobeRgbCoverage: number;
  rec2020Coverage: number;
  srgbVolume: number;
  redXy: [number, number];
  greenXy: [number, number];
  blueXy: [number, number];
  whiteXy: [number, number];
  source: string;
}

export interface AudioCapability {
  supported: boolean;
  edidBasicAudio: boolean;
  endpointName: string | null;
  endpointId: string | null;
  isActive: boolean;
  isDefault: boolean;
  volumePercent: number | null;
  muted: boolean | null;
}

export interface BrightnessCapability {
  supported: boolean;
  method: string;
  current: number | null;
  min: number;
  max: number;
  contrastSupported: boolean;
  contrastCurrent: number | null;
}

export interface TouchCapability {
  supported: boolean;
  maxContacts: number;
  penSupported: boolean;
  deviceNames: string[];
}

export interface DisplayModeOption {
  width: number;
  height: number;
  refreshRates: number[];
  isNative: boolean;
}

export interface DisplayInfo {
  id: string;
  osHandleId: string;
  index: number;
  name: string;
  manufacturer: string;
  manufacturerCode: string;
  productCode: string;
  serialNumber: string | null;
  manufactureYear: number | null;
  manufactureWeek: number | null;
  isPrimary: boolean;
  isBuiltin: boolean;
  connectionType: string;

  bounds: Rect;
  workArea: Rect;
  physicalWidth: number;
  physicalHeight: number;
  scalePercent: number;
  refreshRateHz: number;
  aspectRatio: string;
  orientation: string;

  physicalWidthMm: number | null;
  physicalHeightMm: number | null;
  diagonalInches: number | null;
  ppi: number | null;

  bitsPerChannel: number | null;
  colorEncoding: string | null;
  hdrSupported: boolean;
  hdrEnabled: boolean;
  wcgSupported: boolean;
  wcgEnabled: boolean;
  sdrWhiteLevelNits: number | null;
  gamut: ColorGamutInfo | null;
  iccProfile: string | null;

  audio: AudioCapability;
  brightness: BrightnessCapability;
  touch: TouchCapability;
  currentWallpaper: string | null;

  availableModes: DisplayModeOption[];
  availableScales: number[];
  recommendedScalePercent: number | null;
}

export type WallpaperFit = "fill" | "fit" | "stretch" | "tile" | "center" | "span";

export type UnlockModifier = "ctrl" | "alt" | "shift" | "meta" | "ctrlShift" | "altShift";

export interface BarrierConfig {
  enabled: boolean;
  groups: Record<string, number>;
  unlockModifier: UnlockModifier;
  toggleShortcut: string;
  warpShortcuts: Record<string, string>;
}

export interface BarrierStatus {
  enabled: boolean;
  activeDisplayId: string | null;
  activeGroup: number | null;
  unlockHeld: boolean;
  blockedCount: number;
  accessibilityGranted: boolean;
  platform: string;
}

export type ScreensaverMode =
  | "off"
  | "blackout"
  | "clock"
  | "image"
  | "slideshow"
  | "ambient"
  | "scr";

export interface DisplayScreensaverConfig {
  mode: ScreensaverMode;
  imagePath: string | null;
  folderPath: string | null;
  slideshowIntervalSec: number;
  fitMode: string;
  clockShowSeconds: boolean;
  clockShowDate: boolean;
  ambientTheme: string;
  scrPath: string | null;
  enabledOnIdle: boolean;
}

export interface ScreensaverGlobalConfig {
  idleEnabled: boolean;
  idleTimeoutMinutes: number;
  wakeOnMouseMove: boolean;
  perDisplay: Record<string, DisplayScreensaverConfig>;
}

export type TaskbarPosition = "bottom" | "top" | "left" | "right";
export type MultiMonitorTaskbarAppMode = "all" | "mainAndOpen" | "openOnly";
export type PerMonitorTaskbarVisibility =
  | "followSystem"
  | "alwaysVisible"
  | "autoHide"
  | "hidden";

export interface PerMonitorTaskbarConfig {
  visibility: PerMonitorTaskbarVisibility;
  position: TaskbarPosition;
}

export interface TaskbarSystemState {
  position: TaskbarPosition;
  autoHide: boolean;
  showOnAllDisplays: boolean;
  multiMonitorAppMode: MultiMonitorTaskbarAppMode;
  shareAnyWindow: boolean;
  alignCenter: boolean;
  perDisplayPositions: Record<string, TaskbarPosition>;
}

export interface TaskbarApplyResult {
  state: TaskbarSystemState;
  needsRestart: boolean;
}

export interface TaskbarAppConfig {
  perDisplay: Record<string, PerMonitorTaskbarConfig>;
}

export type WindowPlacementMode = "keepSizeCentered" | "maximize" | "keepRelative";

export interface AppWindowRule {
  id: string;
  enabled: boolean;
  appName: string;
  matchProcess: string;
  matchPath: string | null;
  targetDisplayId: string;
  placement: WindowPlacementMode;
}

export interface AppRoutingConfig {
  enabled: boolean;
  rules: AppWindowRule[];
}

export interface RunningAppInfo {
  processName: string;
  exePath: string;
  windowTitle: string;
  currentDisplayId: string | null;
  windowCount: number;
}

export interface AppConfig {
  barrier: BarrierConfig;
  screensaver: ScreensaverGlobalConfig;
  wallpaperFit: WallpaperFit;
  taskbar: TaskbarAppConfig;
  appRouting: AppRoutingConfig;
}

export interface ScrFileInfo {
  name: string;
  path: string;
}

export interface PlatformInfo {
  os: string;
  accessibilityGranted: boolean;
  supportsScr: boolean;
}

export interface ScreensaverPayload {
  displayId: string;
  displayName: string;
  config: DisplayScreensaverConfig;
  slideshowImages: string[];
  wakeOnMouseMove: boolean;
}

export const GROUP_COLORS: Record<number, { color: string; bg: string; label: string }> = {
  1: { color: "#38bdf8", bg: "rgba(56, 189, 248, 0.16)", label: "组 1" },
  2: { color: "#fb923c", bg: "rgba(251, 146, 60, 0.16)", label: "组 2" },
  3: { color: "#a78bfa", bg: "rgba(167, 139, 250, 0.16)", label: "组 3" },
  4: { color: "#34d399", bg: "rgba(52, 211, 153, 0.16)", label: "组 4" },
};

export function defaultDisplayScreensaver(): DisplayScreensaverConfig {
  return {
    mode: "clock",
    imagePath: null,
    folderPath: null,
    slideshowIntervalSec: 15,
    fitMode: "cover",
    clockShowSeconds: true,
    clockShowDate: true,
    ambientTheme: "aurora",
    scrPath: null,
    enabledOnIdle: true,
  };
}

export const api = {
  getPlatformInfo: () => invoke<PlatformInfo>("get_platform_info"),
  getDisplays: (forceRefresh = false) =>
    invoke<DisplayInfo[]>("get_displays", { forceRefresh }),
  getAppConfig: () => invoke<AppConfig>("get_app_config"),
  setDisplayMode: (
    displayId: string,
    width: number,
    height: number,
    refreshRateHz: number
  ) =>
    invoke<DisplayInfo[]>("set_display_mode", {
      displayId,
      width,
      height,
      refreshRateHz,
    }),
  setDisplayScale: (displayId: string, scalePercent: number) =>
    invoke<DisplayInfo[]>("set_display_scale", { displayId, scalePercent }),
  setBrightness: (displayId: string, value: number) =>
    invoke<void>("set_brightness", { displayId, value }),
  setContrast: (displayId: string, value: number) =>
    invoke<void>("set_contrast", { displayId, value }),
  setAudioVolume: (
    displayId: string,
    endpointId: string,
    volume: number,
    muted?: boolean
  ) => invoke<void>("set_audio_volume", { displayId, endpointId, volume, muted }),
  setWallpaper: (displayId: string, path: string, fit: WallpaperFit) =>
    invoke<void>("set_wallpaper", { displayId, path, fit }),
  updateBarrierConfig: (barrierConfig: BarrierConfig) =>
    invoke<void>("update_barrier_config", { barrierConfig }),
  toggleBarrier: () => invoke<boolean>("toggle_barrier"),
  getBarrierStatus: () => invoke<BarrierStatus>("get_barrier_status"),
  warpToDisplay: (displayId: string) =>
    invoke<void>("warp_to_display", { displayId }),
  updateScreensaverConfig: (screensaverConfig: ScreensaverGlobalConfig) =>
    invoke<void>("update_screensaver_config", { screensaverConfig }),
  startScreensaverDisplay: (displayId: string) =>
    invoke<void>("start_screensaver_display", { displayId }),
  stopScreensaverDisplay: (displayId: string) =>
    invoke<void>("stop_screensaver_display", { displayId }),
  startAllScreensavers: () => invoke<void>("start_all_screensavers"),
  stopAllScreensavers: () => invoke<void>("stop_all_screensavers"),
  getActiveScreensavers: () => invoke<string[]>("get_active_screensavers"),
  getScreensaverPayload: (displayId: string) =>
    invoke<ScreensaverPayload>("get_screensaver_payload", { displayId }),
  listScrFiles: () => invoke<ScrFileInfo[]>("list_scr_files"),
  getTaskbarState: () => invoke<TaskbarSystemState>("get_taskbar_state"),
  setTaskbarGlobal: (opts: {
    autoHide?: boolean;
    showOnAllDisplays?: boolean;
    multiMonitorAppMode?: MultiMonitorTaskbarAppMode;
    shareAnyWindow?: boolean;
    alignCenter?: boolean;
  }) => invoke<TaskbarApplyResult>("set_taskbar_global", opts),
  setTaskbarPosition: (displayId: string | null, position: TaskbarPosition) =>
    invoke<TaskbarApplyResult>("set_taskbar_position", { displayId, position }),
  setPerMonitorTaskbar: (
    displayId: string,
    visibility: PerMonitorTaskbarVisibility
  ) => invoke<void>("set_per_monitor_taskbar", { displayId, visibility }),
  restartTaskbarShell: () => invoke<TaskbarSystemState>("restart_taskbar_shell"),
  listRunningApps: () => invoke<RunningAppInfo[]>("list_running_apps"),
  updateAppRoutingConfig: (appRouting: AppRoutingConfig) =>
    invoke<void>("update_app_routing_config", { appRouting }),
  applyAppRuleNow: (rule: AppWindowRule) =>
    invoke<number>("apply_app_rule_now", { rule }),
};
