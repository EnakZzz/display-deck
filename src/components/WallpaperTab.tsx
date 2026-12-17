import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Image as ImageIcon, FolderOpen } from "lucide-react";
import { api, DisplayInfo, WallpaperFit } from "../types";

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

export const WallpaperTab: React.FC<WallpaperTabProps> = ({
  displays,
  fit,
  onFitChange,
  onUpdated,
  onNotify,
}) => {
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
        onNotify(`已更新显示器 #${display.index} 壁纸`);
      } catch (err) {
        onNotify(`设置壁纸失败: ${err}`);
      }
    }
  };

  return (
    <div className="stack">
      <div className="card row-between wrap">
        <span style={{ fontWeight: 600 }}>适配方式</span>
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

      <div className="grid-cards">
        {displays.map((d) => {
          const thumbSrc = d.currentWallpaper ? convertFileSrc(d.currentWallpaper) : null;
          const fileName = d.currentWallpaper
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
                <span className="tabular" style={{ fontSize: 11, color: "var(--text-muted)" }}>
                  {d.physicalWidth}×{d.physicalHeight}
                </span>
              </div>

              <div className="wp-thumb">
                {thumbSrc ? (
                  <img src={thumbSrc} alt={`显示器 ${d.index} 当前壁纸`} />
                ) : (
                  <ImageIcon size={28} />
                )}
              </div>

              <div className="row" style={{ gap: 8 }}>
                <div className="path-chip" title={d.currentWallpaper ?? undefined}>
                  {fileName}
                </div>
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => handlePickWallpaper(d)}
                >
                  <FolderOpen size={13} />
                  <span>更换</span>
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
