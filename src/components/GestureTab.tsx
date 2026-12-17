import React, { useEffect, useState } from "react";
import { Hand, PanelLeft, ArrowUp, ArrowDown, Play, Minimize2, ShieldAlert, RefreshCw } from "lucide-react";
import { api, DisplayInfo, GestureConfig } from "../types";

interface GestureTabProps {
  displays: DisplayInfo[];
  config: GestureConfig;
  onChange: (next: GestureConfig) => void;
  onNotify: (msg: string) => void;
}

export const GestureTab: React.FC<GestureTabProps> = ({
  displays,
  config,
  onChange,
  onNotify,
}) => {
  const [sysSwipeDisabled, setSysSwipeDisabled] = useState<boolean>(false);
  const [togglingSysSwipe, setTogglingSysSwipe] = useState(false);
  const [needsRestartShell, setNeedsRestartShell] = useState(false);

  useEffect(() => {
    api.getSystemEdgeSwipeDisabled().then(setSysSwipeDisabled).catch(() => {});
  }, []);

  const handleToggleSysEdgeSwipe = async () => {
    if (togglingSysSwipe) return;
    const nextDisable = !sysSwipeDisabled;
    setTogglingSysSwipe(true);
    try {
      const actual = await api.setSystemEdgeSwipeDisabled(nextDisable);
      setSysSwipeDisabled(actual);
      setNeedsRestartShell(true);
      onNotify(
        actual
          ? "已禁用 Windows 左滑小组件，请点「重启资源管理器」生效"
          : "已恢复 Windows 系统边缘滑动，请点「重启资源管理器」生效"
      );
    } catch (e) {
      onNotify(`${e}`);
    } finally {
      setTogglingSysSwipe(false);
    }
  };

  const handleRestartExplorer = async () => {
    try {
      await api.restartTaskbarShell();
      setNeedsRestartShell(false);
      onNotify("资源管理器已重启，边缘滑动设置已生效");
    } catch (e) {
      onNotify(`重启失败: ${e}`);
    }
  };
  const effectiveTargetId =
    config.targetDisplayId && displays.some((d) => d.id === config.targetDisplayId)
      ? config.targetDisplayId
      : displays.find((d) => d.touch.supported)?.id ??
        displays.find((d) => !d.isPrimary)?.id ??
        displays[0]?.id ??
        "";

  const handlePreviewDock = () => {
    api.showArcDock().catch((e) => onNotify(`呼出弧形 Dock 失败: ${e}`));
  };

  const handleTestMinimize = () => {
    api
      .minimizeGestureDisplay()
      .then((n) => onNotify(n > 0 ? `已最小化目标屏 ${n} 个窗口` : "目标屏当前无可见窗口"))
      .catch((e) => onNotify(`最小化失败: ${e}`));
  };

  return (
    <div className="stack">
      <div className="card">
        <div className="row-between wrap">
          <div className="row" style={{ gap: 10 }}>
            <Hand size={16} />
            <span style={{ fontSize: 14, fontWeight: 600 }}>边缘滑动手势与弧形 App Dock</span>
            <label className="switch" style={{ marginLeft: 6 }}>
              <input
                type="checkbox"
                checked={config.enabled}
                onChange={(e) => onChange({ ...config, enabled: e.target.checked })}
              />
              <span className="switch-track" />
              <span className="switch-label">{config.enabled ? "已启用" : "已暂停"}</span>
            </label>
          </div>

          <div className="row" style={{ gap: 8 }}>
            <button type="button" className="btn btn-sm btn-primary" onClick={handlePreviewDock}>
              <Play size={12} />
              <span>预览弧形 Dock</span>
            </button>
            <button type="button" className="btn btn-sm" onClick={handleTestMinimize}>
              <Minimize2 size={12} />
              <span>最小化该屏窗口</span>
            </button>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="row-between wrap">
          <div className="row wrap" style={{ gap: 8 }}>
            <ShieldAlert size={15} />
            <span style={{ fontSize: 13, fontWeight: 600 }}>Windows 系统左滑小组件冲突</span>
            <span className={`badge ${sysSwipeDisabled ? "badge-ok" : "badge-warn"}`}>
              {sysSwipeDisabled ? "已关闭系统左滑小组件" : "系统默认会拉出小组件"}
            </span>
          </div>
          <div className="row" style={{ gap: 8 }}>
            <button
              type="button"
              className={`btn btn-sm ${needsRestartShell ? "btn-primary" : ""}`}
              onClick={handleRestartExplorer}
              title="重启 explorer.exe 与小组件进程以立即重载策略（会关闭文件夹窗口）"
            >
              <RefreshCw size={12} />
              <span>重启资源管理器</span>
            </button>
            <button
              type="button"
              className={`btn btn-sm ${sysSwipeDisabled ? "" : "btn-primary"}`}
              disabled={togglingSysSwipe}
              onClick={handleToggleSysEdgeSwipe}
            >
              {togglingSysSwipe
                ? "等待授权..."
                : sysSwipeDisabled
                  ? "恢复系统默认"
                  : "一键关闭系统小组件滑动"}
            </button>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-title">生效屏幕与手势开关</div>
        <div className="stack" style={{ gap: 0 }}>
          <div className="setting-row">
            <label htmlFor="gesture-target-select" style={{ fontSize: 12.5 }}>
              手势生效屏幕
            </label>
            <select
              id="gesture-target-select"
              className="select"
              style={{ minWidth: 220 }}
              value={effectiveTargetId}
              onChange={(e) => onChange({ ...config, targetDisplayId: e.target.value })}
            >
              {displays.map((d) => (
                <option key={d.id} value={d.id}>
                  #{d.index} {d.name}
                  {d.touch.supported ? " (触摸屏)" : ""}
                  {d.isPrimary ? " (主屏)" : ""}
                </option>
              ))}
            </select>
          </div>

          <div className="setting-row">
            <div className="row" style={{ gap: 8 }}>
              <PanelLeft size={14} />
              <span style={{ fontSize: 12.5 }}>左侧向内滑动 → 呼出半透明弧形 App Dock（支持拖动分屏）</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={config.leftSwipeDock}
                onChange={(e) => onChange({ ...config, leftSwipeDock: e.target.checked })}
              />
              <span className="switch-track" />
            </label>
          </div>

          <div className="setting-row">
            <div className="row" style={{ gap: 8 }}>
              <ArrowUp size={14} />
              <span style={{ fontSize: 12.5 }}>下侧向上滑动 → 最小化该屏应用并显示桌面</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={config.bottomSwipeDesktop}
                onChange={(e) => onChange({ ...config, bottomSwipeDesktop: e.target.checked })}
              />
              <span className="switch-track" />
            </label>
          </div>

          <div className="setting-row" style={{ borderBottom: "none", paddingBottom: 0 }}>
            <div className="row" style={{ gap: 8 }}>
              <ArrowDown size={14} />
              <span style={{ fontSize: 12.5 }}>上侧向下拉 → 启动该屏独立屏保（轻点屏幕关闭）</span>
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={config.topSwipeScreensaver}
                onChange={(e) => onChange({ ...config, topSwipeScreensaver: e.target.checked })}
              />
              <span className="switch-track" />
            </label>
          </div>
        </div>
      </div>

      <div className="card">
        <div className="card-title">灵敏度参数</div>
        <div className="stack" style={{ gap: 10 }}>
          <div className="slider-row">
            <label htmlFor="edge-zone-slider" className="slider-label">
              边缘热区
            </label>
            <input
              id="edge-zone-slider"
              type="range"
              min={24}
              max={240}
              value={config.edgeZonePx}
              className="range-input"
              onChange={(e) =>
                onChange({ ...config, edgeZonePx: Number(e.target.value) })
              }
            />
            <span className="slider-value tabular">{config.edgeZonePx}px</span>
          </div>

          <div className="slider-row">
            <label htmlFor="swipe-dist-slider" className="slider-label">
              触发滑距
            </label>
            <input
              id="swipe-dist-slider"
              type="range"
              min={50}
              max={240}
              value={config.swipeDistancePx}
              className="range-input"
              onChange={(e) =>
                onChange({ ...config, swipeDistancePx: Number(e.target.value) })
              }
            />
            <span className="slider-value tabular">{config.swipeDistancePx}px</span>
          </div>
        </div>
      </div>
    </div>
  );
};
