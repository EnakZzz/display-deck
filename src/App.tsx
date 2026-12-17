import React, { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Monitor,
  RefreshCw,
  Sliders,
  Image as ImageIcon,
  Moon,
  Shield,
  ShieldOff,
  PanelBottom,
  AppWindow,
  SlidersHorizontal,
  Hand,
} from "lucide-react";
import {
  api,
  AppConfig,
  AppRoutingConfig,
  BarrierConfig,
  BarrierStatus,
  DdcExtras,
  DisplayInfo,
  GestureConfig,
  HostHardwareInfo,
  PlatformInfo,
  ScreensaverGlobalConfig,
  TaskbarAppConfig,
  WallpaperFit,
} from "./types";
import { MonitorMap } from "./components/MonitorMap";
import { InspectorTab } from "./components/InspectorTab";
import { WallpaperTab } from "./components/WallpaperTab";
import { ScreensaverTab } from "./components/ScreensaverTab";
import { BarrierTab } from "./components/BarrierTab";
import { TaskbarTab } from "./components/TaskbarTab";
import { AppRoutingTab } from "./components/AppRoutingTab";
import { PanelOsdTab } from "./components/PanelOsdTab";
import { GestureTab } from "./components/GestureTab";
import { ArcDockView } from "./components/ArcDockView";
import { ScreensaverView } from "./components/ScreensaverView";

type TabId =
  | "inspector"
  | "panelosd"
  | "gesture"
  | "wallpaper"
  | "screensaver"
  | "barrier"
  | "taskbar"
  | "apps";

export const App: React.FC = () => {
  const params = new URLSearchParams(window.location.search);
  if (params.get("dock") === "1") {
    return <ArcDockView />;
  }
  const ssDisplayId = params.get("screensaver");
  if (ssDisplayId) {
    return (
      <ScreensaverView
        displayId={ssDisplayId}
        isIdleTriggered={params.get("idle") === "1"}
      />
    );
  }

  return <MainControlApp />;
};

const MainControlApp: React.FC = () => {
  const [displays, setDisplays] = useState<DisplayInfo[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [hostInfo, setHostInfo] = useState<HostHardwareInfo | null>(null);
  const [barrierStatus, setBarrierStatus] = useState<BarrierStatus | null>(null);
  const [activeScreensavers, setActiveScreensavers] = useState<string[]>([]);
  const [tab, setTab] = useState<TabId>("inspector");
  const [refreshing, setRefreshing] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((cur) => (cur === msg ? null : cur));
    }, 2600);
  }, []);

  const loadAll = useCallback(async (forceRefresh = false) => {
    setRefreshing(true);
    try {
      const [dispList, cfg, plat, bStatus, activeSs] = await Promise.all([
        api.getDisplays(forceRefresh),
        api.getAppConfig(),
        api.getPlatformInfo(),
        api.getBarrierStatus(),
        api.getActiveScreensavers(),
      ]);
      setDisplays(dispList);
      setConfig(cfg);
      setPlatform(plat);
      setBarrierStatus(bStatus);
      setActiveScreensavers(activeSs);
      // 异步加载主机显卡接口与 USB 线缆诊断信息，不阻塞主列表显示
      api.getHostHardwareInfo().then(setHostInfo).catch(() => {});
      setSelectedId((prev) =>
        prev && dispList.some((d) => d.id === prev) ? prev : dispList[0]?.id ?? null
      );
    } catch (e) {
      notify(`读取显示器失败: ${e}`);
    } finally {
      setRefreshing(false);
    }
  }, [notify]);

  useEffect(() => {
    loadAll(false);
  }, [loadAll]);

  // Poll barrier live cursor/status every 600ms while main window is visible
  useEffect(() => {
    const t = window.setInterval(() => {
      if (document.visibilityState === "visible") {
        api.getBarrierStatus().then(setBarrierStatus).catch(() => {});
      }
    }, 600);
    return () => window.clearInterval(t);
  }, []);

  // Listen to backend events (shortcut toggle, tray actions, screensaver state)
  useEffect(() => {
    let unlistenToggle: (() => void) | undefined;
    let unlistenSs: (() => void) | undefined;

    listen<boolean>("barrier-toggled", (ev) => {
      setConfig((prev) =>
        prev ? { ...prev, barrier: { ...prev.barrier, enabled: ev.payload } } : prev
      );
      api.getBarrierStatus().then(setBarrierStatus).catch(() => {});
    }).then((u) => (unlistenToggle = u));

    listen<string[]>("screensaver-state-changed", (ev) => {
      setActiveScreensavers(ev.payload);
    }).then((u) => (unlistenSs = u));

    return () => {
      unlistenToggle?.();
      unlistenSs?.();
    };
  }, []);

  const handleBarrierConfigChange = async (next: BarrierConfig) => {
    setConfig((prev) => (prev ? { ...prev, barrier: next } : prev));
    try {
      await api.updateBarrierConfig(next);
      const st = await api.getBarrierStatus();
      setBarrierStatus(st);
    } catch (e) {
      notify(`更新鼠标隔离配置失败: ${e}`);
    }
  };

  const handleCycleGroup = (displayId: string) => {
    if (!config) return;
    const cur = config.barrier.groups[displayId] ?? 1;
    const nextGroup = (cur % 4) + 1;
    handleBarrierConfigChange({
      ...config.barrier,
      groups: { ...config.barrier.groups, [displayId]: nextGroup },
    });
  };

  const handleScreensaverConfigChange = async (next: ScreensaverGlobalConfig) => {
    setConfig((prev) => (prev ? { ...prev, screensaver: next } : prev));
    try {
      await api.updateScreensaverConfig(next);
    } catch (e) {
      notify(`保存屏保配置失败: ${e}`);
    }
  };

  const handleAppRoutingChange = async (next: AppRoutingConfig) => {
    setConfig((prev) => (prev ? { ...prev, appRouting: next } : prev));
    try {
      await api.updateAppRoutingConfig(next);
    } catch (e) {
      notify(`保存应用分屏规则失败: ${e}`);
    }
  };

  const handleGestureConfigChange = async (next: GestureConfig) => {
    setConfig((prev) => (prev ? { ...prev, gesture: next } : prev));
    try {
      await api.updateGestureConfig(next);
    } catch (e) {
      notify(`保存触控手势配置失败: ${e}`);
    }
  };

  const handleQuickToggleBarrier = async () => {
    try {
      const enabled = await api.toggleBarrier();
      setConfig((prev) =>
        prev ? { ...prev, barrier: { ...prev.barrier, enabled } } : prev
      );
      notify(enabled ? "鼠标跨屏隔离已开启" : "鼠标跨屏隔离已关闭");
    } catch (e) {
      notify(`切换失败: ${e}`);
    }
  };

  const selectedDisplay = displays.find((d) => d.id === selectedId) ?? displays[0] ?? null;

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <div className="brand-mark">
            <Monitor size={14} />
          </div>
          <span>DisplayDeck</span>
          <span className="badge tabular">{displays.length} 屏</span>
        </div>

        <div className="topbar-actions">
          {config && (
            <button
              type="button"
              className={`btn ${config.barrier.enabled ? "btn-primary" : ""}`}
              onClick={handleQuickToggleBarrier}
              title={`快捷键 ${config.barrier.toggleShortcut}`}
            >
              {config.barrier.enabled ? <Shield size={13} /> : <ShieldOff size={13} />}
              <span>{config.barrier.enabled ? "隔离中" : "隔离已关"}</span>
            </button>
          )}
          <button
            type="button"
            className="btn"
            disabled={refreshing}
            onClick={() => loadAll(true)}
            aria-label="重新扫描显示器"
          >
            <RefreshCw size={13} className={refreshing ? "spin" : ""} />
            <span>刷新</span>
          </button>
        </div>
      </header>

      <MonitorMap
        displays={displays}
        selectedId={selectedDisplay?.id ?? null}
        onSelect={setSelectedId}
        groups={config?.barrier.groups ?? {}}
        barrierEnabled={config?.barrier.enabled ?? false}
        activeCursorDisplayId={barrierStatus?.activeDisplayId ?? null}
        onCycleGroup={handleCycleGroup}
      />

      <nav className="nav-bar" aria-label="功能分区">
        <div className="segmented" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "inspector"}
            className={`segmented-btn ${tab === "inspector" ? "active" : ""}`}
            onClick={() => setTab("inspector")}
          >
            <Sliders size={13} />
            <span>硬件参数</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "panelosd"}
            className={`segmented-btn ${tab === "panelosd" ? "active" : ""}`}
            onClick={() => setTab("panelosd")}
          >
            <SlidersHorizontal size={13} />
            <span>面板 OSD</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "gesture"}
            className={`segmented-btn ${tab === "gesture" ? "active" : ""}`}
            onClick={() => setTab("gesture")}
          >
            <Hand size={13} />
            <span>触控手势</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "wallpaper"}
            className={`segmented-btn ${tab === "wallpaper" ? "active" : ""}`}
            onClick={() => setTab("wallpaper")}
          >
            <ImageIcon size={13} />
            <span>壁纸</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "screensaver"}
            className={`segmented-btn ${tab === "screensaver" ? "active" : ""}`}
            onClick={() => setTab("screensaver")}
          >
            <Moon size={13} />
            <span>屏保</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "barrier"}
            className={`segmented-btn ${tab === "barrier" ? "active" : ""}`}
            onClick={() => setTab("barrier")}
          >
            <Shield size={13} />
            <span>鼠标隔离</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "taskbar"}
            className={`segmented-btn ${tab === "taskbar" ? "active" : ""}`}
            onClick={() => setTab("taskbar")}
          >
            <PanelBottom size={13} />
            <span>任务栏</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "apps"}
            className={`segmented-btn ${tab === "apps" ? "active" : ""}`}
            onClick={() => setTab("apps")}
          >
            <AppWindow size={13} />
            <span>应用启动屏</span>
          </button>
        </div>

        {activeScreensavers.length > 0 && (
          <button
            type="button"
            className="btn btn-sm btn-danger"
            onClick={() => api.stopAllScreensavers()}
          >
            停止运行中的屏保 ({activeScreensavers.length})
          </button>
        )}
      </nav>

      <main className="content-scroll">
        {tab === "inspector" && selectedDisplay && (
          <InspectorTab
            display={selectedDisplay}
            hostInfo={hostInfo}
            onDisplaysUpdated={setDisplays}
            onDdcUpdated={(displayId: string, ddc: DdcExtras) =>
              setDisplays((prev) =>
                prev.map((d) => (d.id === displayId ? { ...d, ddc } : d))
              )
            }
            onNotify={notify}
          />
        )}

        {tab === "panelosd" && platform && (
          <PanelOsdTab
            hostInfo={hostInfo}
            onNotify={notify}
            onDisplaysMayHaveChanged={() => loadAll(true)}
            platformOs={platform.os}
          />
        )}

        {tab === "gesture" && config && (
          <GestureTab
            displays={displays}
            config={
              config.gesture ?? {
                enabled: true,
                targetDisplayId: null,
                leftSwipeDock: true,
                bottomSwipeDesktop: true,
                topSwipeScreensaver: true,
                edgeZonePx: 36,
                swipeDistancePx: 90,
              }
            }
            onChange={handleGestureConfigChange}
            onNotify={notify}
          />
        )}

        {tab === "wallpaper" && config && (
          <WallpaperTab
            displays={displays}
            fit={config.wallpaperFit}
            onFitChange={(fit: WallpaperFit) =>
              setConfig((prev) => (prev ? { ...prev, wallpaperFit: fit } : prev))
            }
            onUpdated={() => loadAll(true)}
            onNotify={notify}
          />
        )}

        {tab === "screensaver" && config && (
          <ScreensaverTab
            displays={displays}
            config={config.screensaver}
            activeIds={activeScreensavers}
            platform={platform}
            onChange={handleScreensaverConfigChange}
            onNotify={notify}
          />
        )}

        {tab === "barrier" && config && (
          <BarrierTab
            displays={displays}
            config={config.barrier}
            status={barrierStatus}
            onChange={handleBarrierConfigChange}
            onNotify={notify}
          />
        )}

        {tab === "taskbar" && config && (
          <TaskbarTab
            displays={displays}
            config={config.taskbar ?? { perDisplay: {} }}
            platform={platform}
            onConfigChange={(next: TaskbarAppConfig) =>
              setConfig((prev) => (prev ? { ...prev, taskbar: next } : prev))
            }
            onNotify={notify}
          />
        )}

        {tab === "apps" && config && (
          <AppRoutingTab
            displays={displays}
            config={config.appRouting ?? { enabled: true, rules: [] }}
            platform={platform}
            onChange={handleAppRoutingChange}
            onNotify={notify}
          />
        )}
      </main>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
};
