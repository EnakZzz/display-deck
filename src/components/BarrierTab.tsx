import React, { useEffect, useState } from "react";
import { Shield, ShieldOff, Crosshair, AlertTriangle, Check } from "lucide-react";
import {
  api,
  BarrierConfig,
  BarrierStatus,
  DisplayInfo,
  GROUP_COLORS,
  UnlockModifier,
} from "../types";

interface BarrierTabProps {
  displays: DisplayInfo[];
  config: BarrierConfig;
  status: BarrierStatus | null;
  onChange: (next: BarrierConfig) => void;
  onNotify: (msg: string) => void;
}

const MODIFIERS: { value: UnlockModifier; winLabel: string; macLabel: string }[] = [
  { value: "ctrl", winLabel: "Ctrl", macLabel: "Control" },
  { value: "alt", winLabel: "Alt", macLabel: "Option" },
  { value: "shift", winLabel: "Shift", macLabel: "Shift" },
  { value: "meta", winLabel: "Win", macLabel: "Command" },
  { value: "ctrlShift", winLabel: "Ctrl + Shift", macLabel: "Ctrl + Shift" },
  { value: "altShift", winLabel: "Alt + Shift", macLabel: "Opt + Shift" },
];

export const BarrierTab: React.FC<BarrierTabProps> = ({
  displays,
  config,
  status,
  onChange,
  onNotify,
}) => {
  const [toggleShortcutDraft, setToggleShortcutDraft] = useState(config.toggleShortcut);
  const [warpDrafts, setWarpDrafts] = useState<Record<string, string>>(config.warpShortcuts);

  useEffect(() => {
    setToggleShortcutDraft(config.toggleShortcut);
    setWarpDrafts(config.warpShortcuts);
  }, [config.toggleShortcut, config.warpShortcuts]);

  const isMac = status?.platform === "macos";

  const setGroup = (displayId: string, group: number) => {
    onChange({
      ...config,
      groups: { ...config.groups, [displayId]: group },
    });
  };

  const applySplitPreset = () => {
    if (displays.length < 2) return;
    const nextGroups: Record<string, number> = {};
    displays.forEach((d, idx) => {
      nextGroups[d.id] = idx < Math.max(1, displays.length - 1) ? 1 : 2;
    });
    onChange({ ...config, groups: nextGroups, enabled: true });
    onNotify("已将前序屏幕编入组 1、末屏隔离至组 2");
  };

  const saveShortcuts = () => {
    onChange({
      ...config,
      toggleShortcut: toggleShortcutDraft.trim(),
      warpShortcuts: { ...warpDrafts },
    });
    onNotify("全局快捷键已更新");
  };

  return (
    <div className="stack">
      {status && !status.accessibilityGranted && (
        <div
          className="card row"
          style={{
            borderColor: "rgba(251, 191, 36, 0.4)",
            background: "rgba(251, 191, 36, 0.08)",
            color: "var(--warn)",
          }}
        >
          <AlertTriangle size={16} />
          <span>
            macOS 需要在「系统设置 → 隐私与安全性 → 辅助功能」中授予 DisplayDeck 权限后鼠标拦截才会生效。
          </span>
        </div>
      )}

      {/* Master Switch & Live Status */}
      <div className="card row-between wrap">
        <div className="row" style={{ gap: 14 }}>
          <label className="switch">
            <input
              type="checkbox"
              checked={config.enabled}
              onChange={(e) => onChange({ ...config, enabled: e.target.checked })}
            />
            <span className="switch-track" />
            <span className="switch-label" style={{ fontWeight: 600, fontSize: 13 }}>
              鼠标跨屏隔离
            </span>
          </label>

          <span className={`badge ${config.enabled ? "badge-ok" : ""}`}>
            {config.enabled ? <Shield size={12} /> : <ShieldOff size={12} />}
            {config.enabled ? "隔离已启用" : "自由通行"}
          </span>

          {status?.unlockHeld && <span className="badge badge-accent">放行键已按下</span>}
        </div>

        <div className="row" style={{ gap: 10 }}>
          {status && (
            <span className="tabular" style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
              已拦截 {status.blockedCount} 次
            </span>
          )}
          {displays.length >= 2 && (
            <button type="button" className="btn btn-sm" onClick={applySplitPreset}>
              {displays.length >= 3 ? "1+2 同组 / 3 隔离" : "左右隔离"}
            </button>
          )}
        </div>
      </div>

      {/* Group Assignment Table */}
      <div className="card">
        <div className="card-title">显示器分组与瞬移</div>
        <div className="stack" style={{ gap: 10 }}>
          {displays.map((d) => {
            const currentGroup = config.groups[d.id] ?? 1;
            const warpVal = warpDrafts[d.id] ?? "";
            return (
              <div
                key={d.id}
                className="row-between wrap"
                style={{
                  padding: "8px 10px",
                  borderRadius: "var(--radius-sm)",
                  background: "var(--surface-elevated)",
                  border: "1px solid var(--border)",
                }}
              >
                <div className="row" style={{ gap: 8, minWidth: 180 }}>
                  <span className="monitor-num tabular">{d.index}</span>
                  <div>
                    <div style={{ fontWeight: 600, fontSize: 12.5 }}>{d.name}</div>
                    <div className="tabular" style={{ fontSize: 11, color: "var(--text-muted)" }}>
                      {d.physicalWidth}×{d.physicalHeight}
                    </div>
                  </div>
                </div>

                <div className="row wrap" style={{ gap: 6 }}>
                  {[1, 2, 3, 4].map((g) => {
                    const st = GROUP_COLORS[g];
                    const active = currentGroup === g;
                    return (
                      <button
                        key={g}
                        type="button"
                        className="group-chip"
                        aria-pressed={active}
                        style={
                          active
                            ? {
                                color: st.color,
                                background: st.bg,
                                borderColor: `${st.color}88`,
                              }
                            : undefined
                        }
                        onClick={() => setGroup(d.id, g)}
                      >
                        {st.label}
                      </button>
                    );
                  })}
                </div>

                <div className="row" style={{ gap: 6 }}>
                  <input
                    type="text"
                    className="input tabular"
                    style={{ width: 112 }}
                    placeholder={`Ctrl+Alt+${d.index}`}
                    aria-label={`显示器 ${d.index} 瞬移快捷键`}
                    value={warpVal}
                    onChange={(e) =>
                      setWarpDrafts((prev) => ({ ...prev, [d.id]: e.target.value }))
                    }
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    title="将鼠标移至该屏中心"
                    aria-label={`将鼠标瞬移到显示器 ${d.index}`}
                    onClick={() =>
                      api.warpToDisplay(d.id).catch((e) => onNotify(`瞬移失败: ${e}`))
                    }
                  >
                    <Crosshair size={12} />
                    <span>瞬移</span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Unlock Modifier & Global Shortcut */}
      <div className="grid-2">
        <div className="card">
          <div className="card-title">按住临时跨组</div>
          <div className="row wrap" style={{ gap: 6 }}>
            {MODIFIERS.map((m) => {
              const active = config.unlockModifier === m.value;
              return (
                <button
                  key={m.value}
                  type="button"
                  aria-pressed={active}
                  className={`btn btn-sm ${active ? "btn-primary" : ""}`}
                  onClick={() => onChange({ ...config, unlockModifier: m.value })}
                >
                  {isMac ? m.macLabel : m.winLabel}
                </button>
              );
            })}
          </div>
        </div>

        <div className="card">
          <div className="card-title">全局切换开关快捷键</div>
          <div className="row">
            <input
              type="text"
              className="input tabular"
              style={{ flex: 1 }}
              aria-label="切换隔离快捷键"
              placeholder="Ctrl+Alt+B"
              value={toggleShortcutDraft}
              onChange={(e) => setToggleShortcutDraft(e.target.value)}
            />
            <button type="button" className="btn btn-primary" onClick={saveShortcuts}>
              <Check size={13} />
              <span>应用快捷键</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
