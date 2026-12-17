import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Play, Square, FolderOpen, Image as ImageIcon } from "lucide-react";
import {
  api,
  defaultDisplayScreensaver,
  DisplayInfo,
  DisplayScreensaverConfig,
  PlatformInfo,
  ScrFileInfo,
  ScreensaverGlobalConfig,
  ScreensaverMode,
} from "../types";

interface ScreensaverTabProps {
  displays: DisplayInfo[];
  config: ScreensaverGlobalConfig;
  activeIds: string[];
  platform: PlatformInfo | null;
  onChange: (next: ScreensaverGlobalConfig) => void;
  onNotify: (msg: string) => void;
}

const BASE_MODES: { value: ScreensaverMode; label: string }[] = [
  { value: "off", label: "关闭" },
  { value: "blackout", label: "纯黑" },
  { value: "clock", label: "时钟" },
  { value: "image", label: "图片" },
  { value: "slideshow", label: "相册" },
  { value: "ambient", label: "氛围" },
];

export const ScreensaverTab: React.FC<ScreensaverTabProps> = ({
  displays,
  config,
  activeIds,
  platform,
  onChange,
  onNotify,
}) => {
  const [scrFiles, setScrFiles] = useState<ScrFileInfo[]>([]);

  useEffect(() => {
    if (platform?.supportsScr) {
      api.listScrFiles().then(setScrFiles).catch(() => {});
    }
  }, [platform?.supportsScr]);

  const modes = platform?.supportsScr
    ? [...BASE_MODES, { value: "scr" as ScreensaverMode, label: ".scr" }]
    : BASE_MODES;

  const updateDisplayCfg = (
    displayId: string,
    patch: Partial<DisplayScreensaverConfig>
  ) => {
    const prev = config.perDisplay[displayId] ?? defaultDisplayScreensaver();
    onChange({
      ...config,
      perDisplay: {
        ...config.perDisplay,
        [displayId]: { ...prev, ...patch },
      },
    });
  };

  const pickImage = async (displayId: string) => {
    const p = await open({
      multiple: false,
      filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif"] }],
    });
    if (typeof p === "string") {
      updateDisplayCfg(displayId, { imagePath: p });
    }
  };

  const pickFolder = async (displayId: string) => {
    const p = await open({ directory: true, multiple: false });
    if (typeof p === "string") {
      updateDisplayCfg(displayId, { folderPath: p });
    }
  };

  const pickScr = async (displayId: string) => {
    const p = await open({
      multiple: false,
      filters: [{ name: "Windows 屏保", extensions: ["scr"] }],
    });
    if (typeof p === "string") {
      updateDisplayCfg(displayId, { scrPath: p });
    }
  };

  return (
    <div className="stack">
      {/* Global Idle & Master Controls */}
      <div className="card row-between wrap">
        <div className="row wrap" style={{ gap: 16 }}>
          <label className="switch">
            <input
              type="checkbox"
              checked={config.idleEnabled}
              onChange={(e) => onChange({ ...config, idleEnabled: e.target.checked })}
            />
            <span className="switch-track" />
            <span className="switch-label">空闲自动启动</span>
          </label>

          <div className="row" style={{ gap: 6 }}>
            <label htmlFor="idle-mins" style={{ color: "var(--text-muted)", fontSize: 12 }}>
              等待
            </label>
            <input
              id="idle-mins"
              type="number"
              min={1}
              max={120}
              className="input input-sm tabular"
              value={config.idleTimeoutMinutes}
              onChange={(e) =>
                onChange({
                  ...config,
                  idleTimeoutMinutes: Math.max(1, Number(e.target.value) || 1),
                })
              }
            />
            <span style={{ color: "var(--text-muted)", fontSize: 12 }}>分钟</span>
          </div>

          <label className="switch">
            <input
              type="checkbox"
              checked={config.wakeOnMouseMove}
              onChange={(e) => onChange({ ...config, wakeOnMouseMove: e.target.checked })}
            />
            <span className="switch-track" />
            <span className="switch-label">移动鼠标唤醒</span>
          </label>
        </div>

        <div className="row" style={{ gap: 8 }}>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() =>
              api.startAllScreensavers().catch((e) => onNotify(`启动屏保失败: ${e}`))
            }
          >
            <Play size={13} />
            <span>启动全部</span>
          </button>
          <button
            type="button"
            className="btn btn-danger"
            disabled={activeIds.length === 0}
            onClick={() => api.stopAllScreensavers()}
          >
            <Square size={12} />
            <span>全部停止</span>
          </button>
        </div>
      </div>

      {/* Per-Display Screensaver Cards */}
      <div className="stack">
        {displays.map((d) => {
          const dcfg = config.perDisplay[d.id] ?? defaultDisplayScreensaver();
          const isRunning = activeIds.includes(d.id);

          return (
            <div key={d.id} className="card">
              <div className="row-between wrap" style={{ marginBottom: 12 }}>
                <div className="row" style={{ gap: 8 }}>
                  <span className="monitor-num tabular">{d.index}</span>
                  <span style={{ fontWeight: 600 }}>{d.name}</span>
                  {isRunning && <span className="badge badge-ok">运行中</span>}
                </div>

                <div className="row" style={{ gap: 12 }}>
                  <label className="switch">
                    <input
                      type="checkbox"
                      checked={dcfg.enabledOnIdle}
                      onChange={(e) =>
                        updateDisplayCfg(d.id, { enabledOnIdle: e.target.checked })
                      }
                    />
                    <span className="switch-track" />
                    <span className="switch-label">空闲触发</span>
                  </label>

                  {isRunning ? (
                    <button
                      type="button"
                      className="btn btn-sm btn-danger"
                      onClick={() => api.stopScreensaverDisplay(d.id)}
                    >
                      <Square size={11} />
                      <span>停止</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={dcfg.mode === "off"}
                      onClick={() =>
                        api
                          .startScreensaverDisplay(d.id)
                          .catch((e) => onNotify(`启动屏保失败: ${e}`))
                      }
                    >
                      <Play size={11} />
                      <span>独立启动</span>
                    </button>
                  )}
                </div>
              </div>

              <div className="row-between wrap" style={{ gap: 10 }}>
                <div
                  className="segmented segmented-sm"
                  role="radiogroup"
                  aria-label={`显示器 ${d.index} 屏保模式`}
                >
                  {modes.map((m) => (
                    <button
                      key={m.value}
                      type="button"
                      role="radio"
                      aria-checked={dcfg.mode === m.value}
                      className={`segmented-btn ${dcfg.mode === m.value ? "active" : ""}`}
                      onClick={() => updateDisplayCfg(d.id, { mode: m.value })}
                    >
                      {m.label}
                    </button>
                  ))}
                </div>

                {/* Mode-specific inline options */}
                {dcfg.mode === "clock" && (
                  <div className="row" style={{ gap: 14 }}>
                    <label className="switch">
                      <input
                        type="checkbox"
                        checked={dcfg.clockShowSeconds}
                        onChange={(e) =>
                          updateDisplayCfg(d.id, { clockShowSeconds: e.target.checked })
                        }
                      />
                      <span className="switch-track" />
                      <span className="switch-label">秒针</span>
                    </label>
                    <label className="switch">
                      <input
                        type="checkbox"
                        checked={dcfg.clockShowDate}
                        onChange={(e) =>
                          updateDisplayCfg(d.id, { clockShowDate: e.target.checked })
                        }
                      />
                      <span className="switch-track" />
                      <span className="switch-label">日期</span>
                    </label>
                  </div>
                )}

                {dcfg.mode === "ambient" && (
                  <div className="segmented segmented-sm" role="radiogroup" aria-label="氛围主题">
                    {[
                      { id: "aurora", label: "极光" },
                      { id: "starfield", label: "星空" },
                      { id: "minimal_grid", label: "网格" },
                    ].map((t) => (
                      <button
                        key={t.id}
                        type="button"
                        role="radio"
                        aria-checked={dcfg.ambientTheme === t.id}
                        className={`segmented-btn ${dcfg.ambientTheme === t.id ? "active" : ""}`}
                        onClick={() => updateDisplayCfg(d.id, { ambientTheme: t.id })}
                      >
                        {t.label}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              {dcfg.mode === "image" && (
                <div className="row" style={{ marginTop: 10 }}>
                  <div className="path-chip" title={dcfg.imagePath ?? undefined}>
                    {dcfg.imagePath ?? "未选择图片"}
                  </div>
                  <select
                    aria-label="图片缩放方式"
                    className="select"
                    value={dcfg.fitMode}
                    onChange={(e) => updateDisplayCfg(d.id, { fitMode: e.target.value })}
                  >
                    <option value="cover">铺满</option>
                    <option value="contain">适应</option>
                  </select>
                  <button type="button" className="btn" onClick={() => pickImage(d.id)}>
                    <ImageIcon size={13} />
                    <span>选择图片</span>
                  </button>
                </div>
              )}

              {dcfg.mode === "slideshow" && (
                <div className="row wrap" style={{ marginTop: 10 }}>
                  <div className="path-chip" title={dcfg.folderPath ?? undefined}>
                    {dcfg.folderPath ?? "未选择图片目录"}
                  </div>
                  <select
                    aria-label="轮播间隔"
                    className="select tabular"
                    value={dcfg.slideshowIntervalSec}
                    onChange={(e) =>
                      updateDisplayCfg(d.id, {
                        slideshowIntervalSec: Number(e.target.value),
                      })
                    }
                  >
                    <option value={5}>5 秒</option>
                    <option value={15}>15 秒</option>
                    <option value={30}>30 秒</option>
                    <option value={60}>60 秒</option>
                  </select>
                  <button type="button" className="btn" onClick={() => pickFolder(d.id)}>
                    <FolderOpen size={13} />
                    <span>选择目录</span>
                  </button>
                </div>
              )}

              {dcfg.mode === "scr" && (
                <div className="row wrap" style={{ marginTop: 10 }}>
                  <select
                    aria-label="系统 .scr 屏保"
                    className="select"
                    style={{ flex: 1, minWidth: 180 }}
                    value={dcfg.scrPath ?? ""}
                    onChange={(e) =>
                      updateDisplayCfg(d.id, { scrPath: e.target.value || null })
                    }
                  >
                    <option value="">选择系统 .scr 屏保...</option>
                    {scrFiles.map((f) => (
                      <option key={f.path} value={f.path}>
                        {f.name} ({f.path})
                      </option>
                    ))}
                  </select>
                  <button type="button" className="btn" onClick={() => pickScr(d.id)}>
                    <FolderOpen size={13} />
                    <span>浏览</span>
                  </button>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};
