import React, { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  Plus,
  RefreshCw,
  Trash2,
  MoveRight,
  Info,
} from "lucide-react";
import {
  api,
  AppRoutingConfig,
  AppWindowRule,
  DisplayInfo,
  PlatformInfo,
  RunningAppInfo,
  WindowPlacementMode,
} from "../types";

interface AppRoutingTabProps {
  displays: DisplayInfo[];
  config: AppRoutingConfig;
  platform: PlatformInfo | null;
  onChange: (next: AppRoutingConfig) => void;
  onNotify: (msg: string) => void;
}

const PLACEMENTS: { value: WindowPlacementMode; label: string }[] = [
  { value: "keepSizeCentered", label: "居中" },
  { value: "maximize", label: "最大化" },
  { value: "keepRelative", label: "按比例" },
];

export const AppRoutingTab: React.FC<AppRoutingTabProps> = ({
  displays,
  config,
  platform,
  onChange,
  onNotify,
}) => {
  const isMac = platform?.os === "macos";
  const defaultSecondary =
    displays.find((d) => !d.isPrimary)?.id ?? displays[0]?.id ?? "";

  const [runningApps, setRunningApps] = useState<RunningAppInfo[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [draftProcess, setDraftProcess] = useState("");
  const [draftName, setDraftName] = useState("");
  const [draftPath, setDraftPath] = useState<string | null>(null);
  const [draftTargetId, setDraftTargetId] = useState(defaultSecondary);
  const [draftPlacement, setDraftPlacement] =
    useState<WindowPlacementMode>("keepSizeCentered");

  useEffect(() => {
    if (!draftTargetId || !displays.some((d) => d.id === draftTargetId)) {
      setDraftTargetId(defaultSecondary);
    }
  }, [displays, draftTargetId, defaultSecondary]);

  const fetchRunningApps = useCallback(async () => {
    setLoadingApps(true);
    try {
      const list = await api.listRunningApps();
      setRunningApps(list);
    } catch {
      // ignore transient error
    } finally {
      setLoadingApps(false);
    }
  }, []);

  useEffect(() => {
    fetchRunningApps();
  }, [fetchRunningApps]);

  const displayLabel = (d: DisplayInfo) =>
    `#${d.index} ${d.name}${d.isPrimary ? " (主屏)" : ""}`;

  const addRule = (
    processName: string,
    appName: string,
    matchPath: string | null,
    targetDisplayId: string,
    placement: WindowPlacementMode
  ) => {
    const cleanProc = processName.trim();
    if (!cleanProc || !targetDisplayId) return;

    const existing = config.rules.find(
      (r) => r.matchProcess.toLowerCase() === cleanProc.toLowerCase()
    );
    if (existing) {
      const updated = config.rules.map((r) =>
        r.id === existing.id
          ? { ...r, targetDisplayId, placement, enabled: true, matchPath }
          : r
      );
      onChange({ ...config, rules: updated });
      onNotify(`已更新 ${cleanProc} 的优先启动屏幕`);
      return;
    }

    const newRule: AppWindowRule = {
      id: `rule-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      enabled: true,
      appName: appName.trim() || cleanProc.replace(/\.exe$/i, ""),
      matchProcess: cleanProc,
      matchPath,
      targetDisplayId,
      placement,
    };
    onChange({ ...config, rules: [newRule, ...config.rules] });
    onNotify(`已添加 ${newRule.appName} 启动分屏规则`);
  };

  const handleBrowseApp = async () => {
    const picked = await open({
      multiple: false,
      title: isMac ? "选择应用程序 (.app)" : "选择可执行文件 (.exe)",
      filters: isMac
        ? [{ name: "应用程序", extensions: ["app"] }]
        : [{ name: "应用程序", extensions: ["exe"] }],
    });
    if (typeof picked === "string" && picked.length > 0) {
      const base = picked.split(/[/\\]/).pop() ?? picked;
      const cleanLabel = base.replace(/\.(exe|app)$/i, "");
      setDraftProcess(base);
      setDraftName(cleanLabel);
      setDraftPath(null);
      addRule(base, cleanLabel, null, draftTargetId || defaultSecondary, draftPlacement);
    }
  };

  const handleSelectRunningApp = (proc: string) => {
    const found = runningApps.find((a) => a.processName === proc);
    if (!found) return;
    const label = found.processName.replace(/\.(exe|app)$/i, "");
    setDraftProcess(found.processName);
    setDraftName(label);
    setDraftPath(null);
  };

  const handleManualAdd = () => {
    if (!draftProcess.trim()) return;
    addRule(
      draftProcess,
      draftName || draftProcess.replace(/\.(exe|app)$/i, ""),
      draftPath,
      draftTargetId || defaultSecondary,
      draftPlacement
    );
    setDraftProcess("");
    setDraftName("");
    setDraftPath(null);
  };

  const updateRule = (id: string, patch: Partial<AppWindowRule>) => {
    onChange({
      ...config,
      rules: config.rules.map((r) => (r.id === id ? { ...r, ...patch } : r)),
    });
  };

  const deleteRule = (id: string) => {
    onChange({
      ...config,
      rules: config.rules.filter((r) => r.id !== id),
    });
  };

  const handleApplyNow = async (rule: AppWindowRule) => {
    try {
      const moved = await api.applyAppRuleNow(rule);
      if (moved > 0) {
        onNotify(`已将 ${moved} 个 ${rule.appName} 窗口移至目标屏幕`);
      } else {
        onNotify(`当前未发现运行中的 ${rule.matchProcess} 窗口`);
      }
    } catch (e) {
      onNotify(`移动窗口失败: ${e}`);
    }
  };

  return (
    <div className="stack">
      {/* Master Control */}
      <div className="card row-between wrap">
        <div className="row" style={{ gap: 12 }}>
          <label className="switch">
            <input
              type="checkbox"
              checked={config.enabled}
              onChange={(e) => onChange({ ...config, enabled: e.target.checked })}
            />
            <span className="switch-track" />
            <span className="switch-label" style={{ fontWeight: 600, fontSize: 13 }}>
              应用启动自动分屏
            </span>
          </label>
          <span className="badge tabular">{config.rules.length} 条规则</span>
          <span
            className="info-tip"
            title="仅在应用新窗口启动时自动移至指定屏幕，之后手动拖去其他屏幕不会被拉回"
          >
            <Info size={13} />
          </span>
        </div>

        <button type="button" className="btn btn-primary" onClick={handleBrowseApp}>
          <FolderOpen size={13} />
          <span>{isMac ? "选择 .app" : "选择 .exe"}</span>
        </button>
      </div>

      {/* Quick Add Rule Bar */}
      <div className="card">
        <div className="card-title">添加应用规则</div>
        <div className="stack" style={{ gap: 10 }}>
          <div className="row wrap" style={{ gap: 8 }}>
            <select
              aria-label="从正在运行的应用选择"
              className="select"
              style={{ flex: 1, minWidth: 200 }}
              value=""
              onChange={(e) => handleSelectRunningApp(e.target.value)}
            >
              <option value="">
                从当前运行中的应用快速填入 ({runningApps.length})...
              </option>
              {runningApps.map((app) => {
                const disp = displays.find((d) => d.id === app.currentDisplayId);
                return (
                  <option key={app.processName} value={app.processName}>
                    {app.processName}
                    {disp ? ` [当前 #${disp.index}]` : ""}
                    {app.windowTitle ? ` — ${app.windowTitle.slice(0, 32)}` : ""}
                  </option>
                );
              })}
            </select>
            <button
              type="button"
              className="btn btn-icon"
              aria-label="刷新运行中的应用列表"
              title="刷新运行中的应用"
              disabled={loadingApps}
              onClick={fetchRunningApps}
            >
              <RefreshCw size={13} className={loadingApps ? "spin" : ""} />
            </button>
          </div>

          <div className="row wrap" style={{ gap: 8 }}>
            <input
              type="text"
              className="input"
              style={{ flex: 1, minWidth: 160 }}
              aria-label="进程名或程序名"
              placeholder={isMac ? "应用名，如 Safari / WeChat" : "进程名，如 chrome.exe / WeChat.exe"}
              value={draftProcess}
              onChange={(e) => {
                setDraftProcess(e.target.value);
                setDraftName(e.target.value.replace(/\.(exe|app)$/i, ""));
                setDraftPath(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleManualAdd();
              }}
            />

            <select
              aria-label="优先启动屏幕"
              className="select"
              style={{ minWidth: 170 }}
              value={draftTargetId}
              onChange={(e) => setDraftTargetId(e.target.value)}
            >
              {displays.map((d) => (
                <option key={d.id} value={d.id}>
                  {displayLabel(d)}
                </option>
              ))}
            </select>

            <div className="segmented segmented-sm" role="radiogroup" aria-label="窗口放置方式">
              {PLACEMENTS.map((p) => (
                <button
                  key={p.value}
                  type="button"
                  role="radio"
                  aria-checked={draftPlacement === p.value}
                  className={`segmented-btn ${draftPlacement === p.value ? "active" : ""}`}
                  onClick={() => setDraftPlacement(p.value)}
                >
                  {p.label}
                </button>
              ))}
            </div>

            <button
              type="button"
              className="btn btn-primary"
              disabled={!draftProcess.trim() || !draftTargetId}
              onClick={handleManualAdd}
            >
              <Plus size={13} />
              <span>添加</span>
            </button>
          </div>
        </div>
      </div>

      {/* Rules List */}
      <div className="card">
        <div className="card-title">已配置规则</div>

        {config.rules.length === 0 ? (
          <div
            style={{
              padding: "22px 12px",
              textAlign: "center",
              color: "var(--text-dim)",
              fontSize: 12,
            }}
          >
            从上方选择运行中的应用或点击「{isMac ? "选择 .app" : "选择 .exe"}」添加第一条优先启动屏幕规则
          </div>
        ) : (
          <div className="stack" style={{ gap: 9 }}>
            {config.rules.map((rule) => (
              <div
                key={rule.id}
                className="row-between wrap"
                style={{
                  padding: "9px 11px",
                  borderRadius: "var(--radius-sm)",
                  background: "var(--surface-elevated)",
                  border: "1px solid var(--border)",
                  opacity: rule.enabled ? 1 : 0.55,
                }}
              >
                <div className="row" style={{ gap: 10, minWidth: 180 }}>
                  <label className="switch">
                    <input
                      type="checkbox"
                      aria-label={`启用 ${rule.appName} 规则`}
                      checked={rule.enabled}
                      onChange={(e) => updateRule(rule.id, { enabled: e.target.checked })}
                    />
                    <span className="switch-track" />
                  </label>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 600, fontSize: 12.5 }}>{rule.appName}</div>
                    <div
                      style={{
                        fontSize: 11,
                        color: "var(--text-muted)",
                        fontFamily: "ui-monospace, Consolas, monospace",
                      }}
                      title={rule.matchPath ?? rule.matchProcess}
                    >
                      {rule.matchProcess}
                    </div>
                  </div>
                </div>

                <div className="row wrap" style={{ gap: 8 }}>
                  <select
                    aria-label={`${rule.appName} 目标屏幕`}
                    className="select"
                    value={rule.targetDisplayId}
                    onChange={(e) =>
                      updateRule(rule.id, { targetDisplayId: e.target.value })
                    }
                  >
                    {displays.map((d) => (
                      <option key={d.id} value={d.id}>
                        {displayLabel(d)}
                      </option>
                    ))}
                  </select>

                  <div
                    className="segmented segmented-sm"
                    role="radiogroup"
                    aria-label={`${rule.appName} 窗口放置方式`}
                  >
                    {PLACEMENTS.map((p) => (
                      <button
                        key={p.value}
                        type="button"
                        role="radio"
                        aria-checked={rule.placement === p.value}
                        className={`segmented-btn ${rule.placement === p.value ? "active" : ""}`}
                        onClick={() => updateRule(rule.id, { placement: p.value })}
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>

                  <button
                    type="button"
                    className="btn btn-sm"
                    title="立即将该应用已打开的窗口移至目标屏幕"
                    aria-label={`立即移动 ${rule.appName} 窗口`}
                    onClick={() => handleApplyNow(rule)}
                  >
                    <MoveRight size={12} />
                    <span>立即移动</span>
                  </button>

                  <button
                    type="button"
                    className="btn btn-sm btn-danger btn-icon"
                    title="删除规则"
                    aria-label={`删除 ${rule.appName} 规则`}
                    onClick={() => deleteRule(rule.id)}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
