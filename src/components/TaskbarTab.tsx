import React, { useEffect, useState } from "react";
import { Info, RefreshCw, AlertTriangle } from "lucide-react";
import {
  api,
  DisplayInfo,
  MultiMonitorTaskbarAppMode,
  PerMonitorTaskbarVisibility,
  PlatformInfo,
  TaskbarAppConfig,
  TaskbarPosition,
  TaskbarSystemState,
} from "../types";

interface TaskbarTabProps {
  displays: DisplayInfo[];
  config: TaskbarAppConfig;
  platform: PlatformInfo | null;
  onConfigChange: (next: TaskbarAppConfig) => void;
  onNotify: (msg: string) => void;
}

const POSITIONS: { value: TaskbarPosition; label: string }[] = [
  { value: "bottom", label: "底部" },
  { value: "top", label: "顶部" },
  { value: "left", label: "左侧" },
  { value: "right", label: "右侧" },
];

const VIS_MODES: { value: PerMonitorTaskbarVisibility; label: string }[] = [
  { value: "followSystem", label: "跟随系统" },
  { value: "alwaysVisible", label: "常驻显示" },
  { value: "autoHide", label: "仅此屏自动隐藏" },
  { value: "hidden", label: "仅此屏隐藏" },
];

export const TaskbarTab: React.FC<TaskbarTabProps> = ({
  displays,
  config,
  platform,
  onConfigChange,
  onNotify,
}) => {
  const [sysState, setSysState] = useState<TaskbarSystemState | null>(null);
  const [needsRestart, setNeedsRestart] = useState(false);
  const [restarting, setRestarting] = useState(false);

  const isMac = platform?.os === "macos";

  useEffect(() => {
    api.getTaskbarState().then(setSysState).catch(() => {});
  }, [displays.length]);

  const handleGlobalPosition = async (pos: TaskbarPosition) => {
    try {
      const res = await api.setTaskbarPosition(null, pos);
      setSysState(res.state);
      if (res.needsRestart) {
        setNeedsRestart(true);
      } else {
        onNotify(`已切换${isMac ? "程序坞" : "任务栏"}位置`);
      }
      const nextPer = { ...config.perDisplay };
      for (const d of displays) {
        nextPer[d.id] = {
          visibility: nextPer[d.id]?.visibility ?? "followSystem",
          position: pos,
        };
      }
      onConfigChange({ perDisplay: nextPer });
    } catch (e) {
      onNotify(`设置位置失败: ${e}`);
    }
  };

  const handlePerDisplayPosition = async (display: DisplayInfo, pos: TaskbarPosition) => {
    try {
      const res = await api.setTaskbarPosition(display.id, pos);
      setSysState(res.state);
      if (res.needsRestart) {
        setNeedsRestart(true);
      }
      onConfigChange({
        perDisplay: {
          ...config.perDisplay,
          [display.id]: {
            visibility: config.perDisplay[display.id]?.visibility ?? "followSystem",
            position: pos,
          },
        },
      });
      onNotify(`已写入显示器 #${display.index} 任务栏位置`);
    } catch (e) {
      onNotify(`设置失败: ${e}`);
    }
  };

  const handlePerDisplayVisibility = async (
    display: DisplayInfo,
    visibility: PerMonitorTaskbarVisibility
  ) => {
    const prev = config.perDisplay[display.id] ?? {
      visibility: "followSystem",
      position: sysState?.perDisplayPositions[display.id] ?? sysState?.position ?? "bottom",
    };
    onConfigChange({
      perDisplay: {
        ...config.perDisplay,
        [display.id]: { ...prev, visibility },
      },
    });
    try {
      await api.setPerMonitorTaskbar(display.id, visibility);
    } catch (e) {
      onNotify(`更新显示器 #${display.index} 任务栏可见性失败: ${e}`);
    }
  };

  const handleGlobalOption = async (opts: {
    autoHide?: boolean;
    showOnAllDisplays?: boolean;
    multiMonitorAppMode?: MultiMonitorTaskbarAppMode;
    shareAnyWindow?: boolean;
    alignCenter?: boolean;
  }) => {
    try {
      const res = await api.setTaskbarGlobal(opts);
      setSysState(res.state);
      if (res.needsRestart) {
        setNeedsRestart(true);
      }
    } catch (e) {
      onNotify(`保存系统任务栏选项失败: ${e}`);
    }
  };

  const handleRestartShell = async () => {
    setRestarting(true);
    try {
      const fresh = await api.restartTaskbarShell();
      setSysState(fresh);
      setNeedsRestart(false);
      onNotify(isMac ? "已重启 Dock" : "已重启资源管理器，任务栏位置已生效");
    } catch (e) {
      onNotify(`重启失败: ${e}`);
    } finally {
      setRestarting(false);
    }
  };

  const currentPos = sysState?.position ?? "bottom";

  return (
    <div className="stack">
      {needsRestart && (
        <div
          className="card row-between wrap"
          style={{
            borderColor: "rgba(251, 191, 36, 0.42)",
            background: "rgba(251, 191, 36, 0.08)",
            color: "var(--warn)",
          }}
        >
          <div className="row" style={{ gap: 8 }}>
            <AlertTriangle size={15} />
            <span style={{ fontSize: 12 }}>
              {isMac
                ? "多显示器空间设置需重新登录后生效。"
                : "新设置已写入系统，重启资源管理器后生效（会关闭当前打开的文件夹窗口）。"}
            </span>
          </div>
          {!isMac && (
            <div className="row" style={{ gap: 6 }}>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                disabled={restarting}
                onClick={handleRestartShell}
              >
                <RefreshCw size={12} className={restarting ? "spin" : ""} />
                <span>{restarting ? "重启中..." : "立即重启资源管理器"}</span>
              </button>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => setNeedsRestart(false)}
              >
                稍后
              </button>
            </div>
          )}
        </div>
      )}

      {/* Visual Taskbar Position Selector */}
      <div className="card">
        <div className="card-title">
          <span className="row" style={{ gap: 6 }}>
            <span>{isMac ? "程序坞位置" : "任务栏位置（全局）"}</span>
            <span
              className="info-tip"
              title={
                isMac
                  ? "同步修改 macOS Dock 方向"
                  : "同步写入系统 StuckRects3 与所有屏幕的 MMStuckRects3"
              }
            >
              <Info size={13} />
            </span>
          </span>
          {!isMac && (
            <button
              type="button"
              className="btn btn-sm"
              disabled={restarting}
              onClick={handleRestartShell}
              title="重启 explorer.exe 使位置或策略变更立即生效（会关闭文件夹窗口）"
            >
              <RefreshCw size={12} className={restarting ? "spin" : ""} />
              <span>{restarting ? "重启中..." : "重启资源管理器"}</span>
            </button>
          )}
        </div>

        <div className="tb-pos-grid" role="radiogroup" aria-label="任务栏位置">
          {POSITIONS.map((p) => {
            const active = currentPos === p.value;
            const disabled = isMac && p.value === "top";
            return (
              <button
                key={p.value}
                type="button"
                role="radio"
                aria-checked={active}
                disabled={disabled}
                className={`tb-pos-card ${active ? "active" : ""}`}
                onClick={() => handleGlobalPosition(p.value)}
              >
                <div className="tb-screen-mock">
                  <div className={`tb-bar-mock ${p.value}`}>
                    <span className="tb-dot" />
                    <span className="tb-dot" />
                    <span className="tb-dot" />
                    <span className="tb-dot" />
                  </div>
                </div>
                <span style={{ fontSize: 12, fontWeight: active ? 600 : 500 }}>{p.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* System Taskbar Behaviors */}
      <div className="card">
        <div className="card-title">{isMac ? "系统程序坞与多屏空间" : "系统任务栏行为"}</div>

        <div className="setting-row">
          <div className="row" style={{ gap: 6 }}>
            <label htmlFor="tb-autohide" style={{ fontSize: 12.5 }}>
              {isMac ? "自动隐藏程序坞" : "自动隐藏任务栏"}
            </label>
            {!isMac && currentPos !== "bottom" && (
              <span
                className="info-tip"
                title="Windows 原生自动隐藏仅在底部完整支持；如需顶/左/右侧或单屏自动隐藏，可使用下方「仅此屏自动隐藏」"
              >
                <Info size={12} />
              </span>
            )}
          </div>
          <label className="switch">
            <input
              id="tb-autohide"
              type="checkbox"
              checked={sysState?.autoHide ?? false}
              onChange={(e) => handleGlobalOption({ autoHide: e.target.checked })}
            />
            <span className="switch-track" />
          </label>
        </div>

        <div className="setting-row">
          <label htmlFor="tb-show-all" style={{ fontSize: 12.5 }}>
            {isMac ? "每个显示器拥有独立菜单栏与空间" : "在所有显示器上显示任务栏"}
          </label>
          <label className="switch">
            <input
              id="tb-show-all"
              type="checkbox"
              checked={sysState?.showOnAllDisplays ?? true}
              onChange={(e) => handleGlobalOption({ showOnAllDisplays: e.target.checked })}
            />
            <span className="switch-track" />
          </label>
        </div>

        {!isMac && (
          <>
            <div className="setting-row">
              <label htmlFor="tb-mm-mode" style={{ fontSize: 12.5 }}>
                多显示器任务栏应用显示位置
              </label>
              <select
                id="tb-mm-mode"
                className="select"
                disabled={sysState ? !sysState.showOnAllDisplays : false}
                value={sysState?.multiMonitorAppMode ?? "all"}
                onChange={(e) =>
                  handleGlobalOption({
                    multiMonitorAppMode: e.target.value as MultiMonitorTaskbarAppMode,
                  })
                }
              >
                <option value="all">所有任务栏</option>
                <option value="mainAndOpen">主任务栏和打开窗口的任务栏</option>
                <option value="openOnly">打开窗口的任务栏</option>
              </select>
            </div>

            <div className="setting-row">
              <label htmlFor="tb-share-win" style={{ fontSize: 12.5 }}>
                从任务栏共享任何窗口
              </label>
              <label className="switch">
                <input
                  id="tb-share-win"
                  type="checkbox"
                  checked={sysState?.shareAnyWindow ?? true}
                  onChange={(e) => handleGlobalOption({ shareAnyWindow: e.target.checked })}
                />
                <span className="switch-track" />
              </label>
            </div>

            <div className="setting-row">
              <span style={{ fontSize: 12.5 }}>任务栏对齐方式</span>
              <div className="segmented segmented-sm" role="radiogroup" aria-label="任务栏对齐方式">
                <button
                  type="button"
                  role="radio"
                  aria-checked={!(sysState?.alignCenter ?? true)}
                  className={`segmented-btn ${!(sysState?.alignCenter ?? true) ? "active" : ""}`}
                  onClick={() => handleGlobalOption({ alignCenter: false })}
                >
                  左对齐
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={sysState?.alignCenter ?? true}
                  className={`segmented-btn ${sysState?.alignCenter ?? true ? "active" : ""}`}
                  onClick={() => handleGlobalOption({ alignCenter: true })}
                >
                  居中
                </button>
              </div>
            </div>
          </>
        )}
      </div>

      {/* Per-Monitor Independent Taskbar Settings */}
      {!isMac && (
        <div className="card">
          <div className="card-title">
            <span>每块屏幕独立设置</span>
            <span
              className="info-tip"
              title="可见性与「仅此屏自动隐藏」实时独立生效（不受系统全局限制，退出应用后自动还原）；单屏位置写入该屏独立 MMStuckRects3 配置"
            >
              <Info size={13} />
            </span>
          </div>

          <div className="stack" style={{ gap: 10 }}>
            {displays.map((d) => {
              const perCfg = config.perDisplay[d.id];
              const vis: PerMonitorTaskbarVisibility = perCfg?.visibility ?? "followSystem";
              const pos: TaskbarPosition =
                sysState?.perDisplayPositions[d.id] ?? perCfg?.position ?? currentPos;

              return (
                <div
                  key={d.id}
                  style={{
                    padding: "10px 12px",
                    borderRadius: "var(--radius-sm)",
                    background: "var(--surface-elevated)",
                    border: "1px solid var(--border)",
                    display: "flex",
                    flexDirection: "column",
                    gap: 10,
                  }}
                >
                  <div className="row-between wrap">
                    <div className="row" style={{ gap: 8 }}>
                      <span className="monitor-num tabular">{d.index}</span>
                      <span style={{ fontWeight: 600 }}>{d.name}</span>
                      {d.isPrimary && <span className="badge badge-accent">主屏</span>}
                    </div>

                    <div
                      className="segmented segmented-sm"
                      role="radiogroup"
                      aria-label={`显示器 ${d.index} 任务栏位置`}
                    >
                      {POSITIONS.map((p) => (
                        <button
                          key={p.value}
                          type="button"
                          role="radio"
                          aria-checked={pos === p.value}
                          className={`segmented-btn ${pos === p.value ? "active" : ""}`}
                          onClick={() => handlePerDisplayPosition(d, p.value)}
                        >
                          {p.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="row-between wrap">
                    <span style={{ fontSize: 12, color: "var(--text-muted)" }}>显示方式</span>
                    <div
                      className="segmented segmented-sm"
                      role="radiogroup"
                      aria-label={`显示器 ${d.index} 任务栏显示方式`}
                    >
                      {VIS_MODES.map((m) => (
                        <button
                          key={m.value}
                          type="button"
                          role="radio"
                          aria-checked={vis === m.value}
                          className={`segmented-btn ${vis === m.value ? "active" : ""}`}
                          onClick={() => handlePerDisplayVisibility(d, m.value)}
                        >
                          {m.label}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
};
