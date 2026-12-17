import React, { useCallback, useEffect, useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Image as ImageIcon,
  FolderOpen,
  Sparkles,
  Play,
  Pause,
  Volume2,
  VolumeX,
  RefreshCw,
  X,
  Search,
} from "lucide-react";
import {
  api,
  DisplayInfo,
  WallpaperEngineItem,
  WallpaperEngineStatus,
  WallpaperFit,
} from "../types";

interface WallpaperTabProps {
  displays: DisplayInfo[];
  fit: WallpaperFit;
  onFitChange: (fit: WallpaperFit) => void;
  onUpdated: () => void;
  onNotify: (msg: string) => void;
}

const FIT_OPTIONS: { value: WallpaperFit; label: string }[] = [
  { value: "fill", label: "填充" },
  { value: "fit", label: "适应" },
  { value: "stretch", label: "拉伸" },
  { value: "center", label: "居中" },
  { value: "tile", label: "平铺" },
  { value: "span", label: "跨屏" },
];

type SourceFilter = "all" | "workshop" | "myprojects" | "default";

const SOURCE_LABELS: { value: SourceFilter; label: string }[] = [
  { value: "all", label: "全部" },
  { value: "workshop", label: "创意工坊" },
  { value: "myprojects", label: "自建" },
  { value: "default", label: "内置" },
];

export const WallpaperTab: React.FC<WallpaperTabProps> = ({
  displays,
  fit,
  onFitChange,
  onUpdated,
  onNotify,
}) => {
  const [weStatus, setWeStatus] = useState<WallpaperEngineStatus | null>(null);
  const [weLoading, setWeLoading] = useState(false);
  const [weBusy, setWeBusy] = useState(false);
  const [sourceFilter, setSourceFilter] = useState<SourceFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");

  const loadWeStatus = useCallback(async () => {
    setWeLoading(true);
    try {
      const st = await api.getWallpaperEngineStatus();
      setWeStatus(st);
    } catch {
      // ignore if unsupported
    } finally {
      setWeLoading(false);
    }
  }, []);

  useEffect(() => {
    loadWeStatus();
  }, [loadWeStatus]);

  const weById = useMemo(() => {
    const map = new Map<string, WallpaperEngineItem>();
    for (const item of weStatus?.wallpapers ?? []) {
      map.set(item.id, item);
    }
    return map;
  }, [weStatus]);

  const filteredWallpapers = useMemo(() => {
    const list = weStatus?.wallpapers ?? [];
    const q = searchQuery.trim().toLowerCase();
    return list.filter((w) => {
      if (sourceFilter !== "all" && w.source !== sourceFilter) return false;
      if (q && !w.title.toLowerCase().includes(q) && !w.wallpaperType.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [weStatus, sourceFilter, searchQuery]);

  const handlePickWallpaper = async (display: DisplayInfo) => {
    const selected = await open({
      multiple: false,
      title: `选择显示器 #${display.index} 的壁纸`,
      filters: [
        {
          name: "图片",
          extensions: ["png", "jpg", "jpeg", "webp", "bmp", "heic"],
        },
      ],
    });
    if (typeof selected === "string" && selected.length > 0) {
      try {
        await api.setWallpaper(display.id, selected, fit);
        onUpdated();
        onNotify(`已更新显示器 #${display.index} 静态壁纸`);
      } catch (err) {
        onNotify(`设置壁纸失败: ${err}`);
      }
    }
  };

  const handleApplyWe = async (displayIndex: number, item: WallpaperEngineItem) => {
    if (weBusy) return;
    setWeBusy(true);
    try {
      const next = await api.applyWeWallpaper(displayIndex, item.projectJsonPath);
      setWeStatus(next);
      onNotify(`已将「${item.title}」应用至显示器 #${displayIndex}`);
    } catch (e) {
      onNotify(`应用 Wallpaper Engine 壁纸失败: ${e}`);
    } finally {
      setWeBusy(false);
    }
  };

  const handleCloseWe = async (displayIndex: number) => {
    if (weBusy) return;
    setWeBusy(true);
    try {
      const next = await api.closeWeWallpaper(displayIndex);
      setWeStatus(next);
      onNotify(`已移除显示器 #${displayIndex} 的动态壁纸`);
    } catch (e) {
      onNotify(`移除动态壁纸失败: ${e}`);
    } finally {
      setWeBusy(false);
    }
  };

  const handlePlayback = async (action: "play" | "pause" | "mute" | "unmute") => {
    try {
      await api.controlWePlayback(action);
      const label =
        action === "play"
          ? "继续播放"
          : action === "pause"
            ? "已暂停"
            : action === "mute"
              ? "已静音"
              : "已取消静音";
      onNotify(`Wallpaper Engine ${label}`);
    } catch (e) {
      onNotify(`控制失败: ${e}`);
    }
  };

  return (
    <div className="stack">
      <div className="card row-between wrap">
        <span style={{ fontWeight: 600 }}>静态壁纸适配方式</span>
        <div className="segmented segmented-sm" role="radiogroup" aria-label="壁纸适配方式">
          {FIT_OPTIONS.map((opt) => (
            <button
              key={opt.value}
              type="button"
              role="radio"
              aria-checked={fit === opt.value}
              className={`segmented-btn ${fit === opt.value ? "active" : ""}`}
              onClick={() => onFitChange(opt.value)}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      {/* Per-display current wallpaper cards */}
      <div className="grid-cards">
        {displays.map((d) => {
          const activeWeId = weStatus?.activeByDisplayIndex[String(d.index)];
          const activeWeItem = activeWeId ? weById.get(activeWeId) : undefined;

          const thumbSrc = activeWeItem?.previewPath
            ? convertFileSrc(activeWeItem.previewPath)
            : d.currentWallpaper
              ? convertFileSrc(d.currentWallpaper)
              : null;

          const displayLabel = activeWeItem
            ? `WE · ${activeWeItem.title}`
            : d.currentWallpaper
              ? d.currentWallpaper.split(/[/\\]/).pop()
              : "未读取到路径";

          return (
            <div key={d.id} className="card">
              <div className="row-between" style={{ marginBottom: 10 }}>
                <div className="row" style={{ gap: 6, minWidth: 0 }}>
                  <span className="monitor-num tabular">{d.index}</span>
                  <span
                    style={{
                      fontWeight: 600,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                    title={d.name}
                  >
                    {d.name}
                  </span>
                </div>
                <div className="row" style={{ gap: 6 }}>
                  {activeWeItem && (
                    <span className="badge badge-accent" style={{ height: 20, fontSize: 10.5 }}>
                      <Sparkles size={10} /> WE
                    </span>
                  )}
                  <span className="tabular" style={{ fontSize: 11, color: "var(--text-muted)" }}>
                    {d.physicalWidth}×{d.physicalHeight}
                  </span>
                </div>
              </div>

              <div className="wp-thumb">
                {thumbSrc ? (
                  <img src={thumbSrc} alt={`显示器 ${d.index} 当前壁纸`} />
                ) : (
                  <ImageIcon size={28} />
                )}
              </div>

              <div className="row" style={{ gap: 6 }}>
                <div
                  className="path-chip"
                  title={activeWeItem?.projectJsonPath ?? d.currentWallpaper ?? undefined}
                >
                  {displayLabel}
                </div>
                {activeWeItem && (
                  <button
                    type="button"
                    className="btn btn-sm btn-danger"
                    disabled={weBusy}
                    onClick={() => handleCloseWe(d.index)}
                    title="移除该屏的 Wallpaper Engine 动态壁纸"
                  >
                    <X size={12} />
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => handlePickWallpaper(d)}
                >
                  <FolderOpen size={13} />
                  <span>图片</span>
                </button>
              </div>
            </div>
          );
        })}
      </div>

      {/* Wallpaper Engine Library Integration */}
      <div className="card">
        <div className="row-between wrap" style={{ marginBottom: 12 }}>
          <div className="row wrap" style={{ gap: 8 }}>
            <Sparkles size={15} />
            <span style={{ fontWeight: 600, fontSize: 13.5 }}>Wallpaper Engine 壁纸库</span>
            {weStatus?.installed ? (
              <span className={`badge ${weStatus.running ? "badge-ok" : "badge-warn"}`}>
                {weStatus.running ? "运行中" : "已安装（未运行）"}
              </span>
            ) : (
              <span className="badge">未检测到安装</span>
            )}
            {weStatus?.installed && (
              <span className="badge tabular">{weStatus.wallpapers.length} 个壁纸</span>
            )}
          </div>

          <div className="row wrap" style={{ gap: 6 }}>
            {weStatus?.installed && (
              <>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => handlePlayback("play")}
                  title="播放全部动态壁纸"
                >
                  <Play size={12} />
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => handlePlayback("pause")}
                  title="暂停全部动态壁纸"
                >
                  <Pause size={12} />
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => handlePlayback("unmute")}
                  title="取消静音"
                >
                  <Volume2 size={12} />
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => handlePlayback("mute")}
                  title="静音"
                >
                  <VolumeX size={12} />
                </button>
              </>
            )}
            <button
              type="button"
              className="btn btn-sm"
              disabled={weLoading}
              onClick={loadWeStatus}
            >
              <RefreshCw size={12} className={weLoading ? "spin" : ""} />
              <span>刷新库</span>
            </button>
          </div>
        </div>

        {!weStatus?.installed ? (
          <div style={{ color: "var(--text-dim)", fontSize: 12 }}>
            未检测到 Wallpaper Engine（支持自动扫描 Steam 安装目录与创意工坊 431960）。
          </div>
        ) : (
          <div className="stack" style={{ gap: 12 }}>
            <div className="row-between wrap" style={{ gap: 10 }}>
              <div className="segmented segmented-sm" role="radiogroup" aria-label="壁纸来源">
                {SOURCE_LABELS.map((s) => (
                  <button
                    key={s.value}
                    type="button"
                    role="radio"
                    aria-checked={sourceFilter === s.value}
                    className={`segmented-btn ${sourceFilter === s.value ? "active" : ""}`}
                    onClick={() => setSourceFilter(s.value)}
                  >
                    {s.label}
                  </button>
                ))}
              </div>

              <div className="row" style={{ gap: 6, flex: "0 1 220px" }}>
                <Search size={13} style={{ color: "var(--text-dim)" }} />
                <input
                  type="text"
                  className="input"
                  style={{ width: "100%" }}
                  placeholder="搜索已安装壁纸..."
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                />
              </div>
            </div>

            {filteredWallpapers.length === 0 ? (
              <div style={{ color: "var(--text-dim)", fontSize: 12, padding: "12px 0" }}>
                没有匹配的 Wallpaper Engine 壁纸
              </div>
            ) : (
              <div className="grid-cards">
                {filteredWallpapers.map((item) => {
                  const previewSrc = item.previewPath ? convertFileSrc(item.previewPath) : null;
                  const sourceTag =
                    item.source === "workshop"
                      ? "工坊"
                      : item.source === "myprojects"
                        ? "自建"
                        : "内置";
                  return (
                    <div
                      key={item.id}
                      style={{
                        padding: 10,
                        borderRadius: "var(--radius-sm)",
                        background: "var(--surface-elevated)",
                        border: "1px solid var(--border)",
                      }}
                    >
                      <div className="wp-thumb" style={{ marginBottom: 8 }}>
                        {previewSrc ? (
                          <img src={previewSrc} alt={item.title} loading="lazy" />
                        ) : (
                          <ImageIcon size={24} />
                        )}
                      </div>

                      <div className="row-between" style={{ marginBottom: 8, gap: 6 }}>
                        <span
                          style={{
                            fontWeight: 600,
                            fontSize: 12.5,
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                          title={item.title}
                        >
                          {item.title}
                        </span>
                        <span className="badge" style={{ height: 19, fontSize: 10 }}>
                          {sourceTag} · {item.wallpaperType}
                        </span>
                      </div>

                      <div className="row wrap" style={{ gap: 6 }}>
                        {displays.map((d) => {
                          const isActiveHere =
                            weStatus.activeByDisplayIndex[String(d.index)] === item.id;
                          return (
                            <button
                              key={d.id}
                              type="button"
                              className={`btn btn-sm tabular ${isActiveHere ? "btn-primary" : ""}`}
                              disabled={weBusy}
                              onClick={() => handleApplyWe(d.index, item)}
                              title={`应用到显示器 #${d.index} (${d.name})`}
                            >
                              {isActiveHere ? `✓ #${d.index}` : `设为 #${d.index}`}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
