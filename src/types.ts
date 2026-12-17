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

export interface VcpEnumOption {
  value: number;
  label: string;
}

export interface DdcExtras {
  available: boolean;
  model: string | null;
  rawCaps: string | null;
  inputSourceCurrent: number | null;
  inputSourceOptions: VcpEnumOption[];
  colorTempCurrent: number | null;
  colorTempOptions: VcpEnumOption[];
  sharpnessCurrent: number | null;
  sharpnessMax: number;
  volumeCurrent: number | null;
  volumeMax: number;
  powerModeCurrent: number | null;
  powerModeOptions: VcpEnumOption[];
  osdButtonControl: boolean;
}

export interface EhomeweiOsdState {
  rotation180: number;
  sight: number;
  dcr: number;
  reset: number;
  port: number;
  autoPort: number;
  mute: number;
  displayMode: number;
  volume: number;
  brightness: number;
  contrast: number;
  red: number;
  green: number;
  blue: number;
  colorMode: number;
  hue: number;
  saturation: number;
  language: number;
  hdrSwitch: number;
  hdrStatus: number;
  music: number;
  eyeshield: number;
  text: number;
  aspectRatio: number;
  freeSync: number;
}

export interface EhomeweiStatus {
  platformSupported: boolean;
  connected: boolean;
  magic: string | null;
  model: string | null;
  deviceType: number[] | null;
  error: string | null;
  state: EhomeweiOsdState | null;
}

export interface DisplayModeOption {
  width: number;
  height: number;
  refreshRates: number[];
  isNative: boolean;
}

export interface LinkBandwidthInfo {
  interfaceVersion: string;
  maxGbps: number;
  requiredGbps: number;
  utilizationPercent: number;
  nearLimit: boolean;
  note: string;
}

export interface GpuPortInfo {
  connectorType: string;
  active: boolean;
  targetName: string | null;
}

export interface GpuAdapterInfo {
  name: string;
  driverVersion: string | null;
  isVirtual: boolean;
  ports: GpuPortInfo[];
}

export interface UsbLinkIssue {
  name: string;
  instanceId: string;
  status: string;
}

export interface HostHardwareInfo {
  motherboard: string | null;
  cpu: string | null;
  hasDpAltTypeC: boolean;
  typeCNote: string;
  gpus: GpuAdapterInfo[];
  ehomeweiHidPresent: boolean;
  ehomeweiTouchPresent: boolean;
  usbIssues: UsbLinkIssue[];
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
  ddc: DdcExtras;

  availableModes: DisplayModeOption[];
  availableScales: number[];
  recommendedScalePercent: number | null;
  linkBandwidth: LinkBandwidthInfo | null;
}

export interface WallpaperEngineItem {
  id: string;
  title: string;
  wallpaperType: string;
  source: string;
  projectJsonPath: string;
  previewPath: string | null;
  folderPath: string;
}

export interface WallpaperEngineStatus {
  installed: boolean;
  running: boolean;
  exePath: string | null;
  wallpapers: WallpaperEngineItem[];
  activeByDisplayIndex: Record<string, string>;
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

export type SplitZone = "left" | "right" | "top" | "bottom" | "full";

export interface DockAppItem {
  hwnd: number;
  processName: string;
  title: string;
  exePath: string;
  iconDataUrl: string | null;
  isMinimized: boolean;
  onTargetDisplay: boolean;
}

export interface GestureConfig {
  enabled: boolean;
  targetDisplayId: string | null;
  leftSwipeDock: boolean;
  bottomSwipeDesktop: boolean;
  topSwipeScreensaver: boolean;
  edgeZonePx: number;
  swipeDistancePx: number;
}

export interface AppConfig {
  barrier: BarrierConfig;
  screensaver: ScreensaverGlobalConfig;
  wallpaperFit: WallpaperFit;
  taskbar: TaskbarAppConfig;
  appRouting: AppRoutingConfig;
  gesture: GestureConfig;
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
  setDisplayHdr: (displayId: string, enabled: boolean) =>
    invoke<DisplayInfo[]>("set_display_hdr", { displayId, enabled }),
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
  setDdcVcp: (displayId: string, code: number, value: number) =>
    invoke<DdcExtras>("set_ddc_vcp", { displayId, code, value }),
  getHostHardwareInfo: () => invoke<HostHardwareInfo>("get_host_hardware_info"),
  updateGestureConfig: (gestureConfig: GestureConfig) =>
    invoke<void>("update_gesture_config", { gestureConfig }),
  showArcDock: () => invoke<void>("show_arc_dock"),
  hideArcDock: () => invoke<void>("hide_arc_dock"),
  getDockApps: () => invoke<DockAppItem[]>("get_dock_apps"),
  activateDockApp: (hwnd: number) => invoke<void>("activate_dock_app", { hwnd }),
  snapDockApp: (hwnd: number, zone: SplitZone) =>
    invoke<void>("snap_dock_app", { hwnd, zone }),
  minimizeGestureDisplay: () => invoke<number>("minimize_gesture_display"),
  getSystemEdgeSwipeDisabled: () => invoke<boolean>("get_system_edge_swipe_disabled"),
  setSystemEdgeSwipeDisabled: (disable: boolean) =>
    invoke<boolean>("set_system_edge_swipe_disabled", { disable }),
  getWallpaperEngineStatus: () =>
    invoke<WallpaperEngineStatus>("get_wallpaper_engine_status"),
  applyWeWallpaper: (displayIndex: number, projectJsonPath: string) =>
    invoke<WallpaperEngineStatus>("apply_we_wallpaper", {
      displayIndex,
      projectJsonPath,
    }),
  closeWeWallpaper: (displayIndex: number) =>
    invoke<WallpaperEngineStatus>("close_we_wallpaper", { displayIndex }),
  controlWePlayback: (action: "play" | "pause" | "mute" | "unmute") =>
    invoke<void>("control_we_playback", { action }),
  getEhomeweiStatus: () => invoke<EhomeweiStatus>("get_ehomewei_status"),
  setEhomeweiItem: (
    page: number,
    item: number,
    value: number,
    confirmed = false
  ) =>
    invoke<EhomeweiStatus>("set_ehomewei_item", {
      page,
      item,
      value,
      confirmed,
    }),
};
