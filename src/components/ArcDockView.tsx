import React, { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AppWindow,
  PanelLeft,
  PanelRight,
  PanelTop,
  PanelBottom,
  Maximize2,
  X,
} from "lucide-react";
import { api, DockAppItem, SplitZone } from "../types";

interface DragState {
  app: DockAppItem;
  startX: number;
  startY: number;
  curX: number;
  curY: number;
  dragging: boolean;
}

const ZONES: { zone: SplitZone; label: string; icon: React.ReactNode; areaClass: string }[] = [
  { zone: "left", label: "左半屏", icon: <PanelLeft size={20} />, areaClass: "zone-left" },
  { zone: "right", label: "右半屏", icon: <PanelRight size={20} />, areaClass: "zone-right" },
  { zone: "top", label: "上半屏", icon: <PanelTop size={18} />, areaClass: "zone-top" },
  { zone: "bottom", label: "下半屏", icon: <PanelBottom size={18} />, areaClass: "zone-bottom" },
  { zone: "full", label: "全屏", icon: <Maximize2 size={18} />, areaClass: "zone-full" },
];

export const ArcDockView: React.FC = () => {
  const [apps, setApps] = useState<DockAppItem[]>([]);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [hoverZone, setHoverZone] = useState<SplitZone | null>(null);
  const zoneRefs = useRef<Record<SplitZone, HTMLDivElement | null>>({
    left: null,
    right: null,
    top: null,
    bottom: null,
    full: null,
  });

  const loadApps = useCallback(() => {
    api.getDockApps().then(setApps).catch(() => {});
  }, []);

  useEffect(() => {
    // Transparent root for the overlay window
    document.documentElement.classList.add("dock-transparent");
    document.body.classList.add("dock-transparent");
    loadApps();

    let unlisten: (() => void) | undefined;
    listen("arc-dock-opened", () => {
      setDrag(null);
      setHoverZone(null);
      loadApps();
    }).then((u) => {
      unlisten = u;
    });

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        api.hideArcDock().catch(() => {});
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten?.();
    };
  }, [loadApps]);

  const hitTestZone = (clientX: number, clientY: number): SplitZone | null => {
    for (const z of ZONES) {
      const el = zoneRefs.current[z.zone];
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom) {
        return z.zone;
      }
    }
    return null;
  };

  useEffect(() => {
    if (!drag) return;

    const onMove = (e: PointerEvent) => {
      const dist = Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY);
      const isDragging = drag.dragging || dist > 14;
      setDrag((cur) =>
        cur
          ? { ...cur, curX: e.clientX, curY: e.clientY, dragging: isDragging }
          : null
      );
      if (isDragging) {
        setHoverZone(hitTestZone(e.clientX, e.clientY));
      }
    };

    const onUp = (e: PointerEvent) => {
      const wasDragging = drag.dragging || Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 14;
      const targetApp = drag.app;
      setDrag(null);
      setHoverZone(null);

      if (wasDragging) {
        const z = hitTestZone(e.clientX, e.clientY);
        if (z) {
          api.snapDockApp(targetApp.hwnd, z).catch(() => {});
        }
      } else {
        api.activateDockApp(targetApp.hwnd).catch(() => {});
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [drag]);

  return (
    <div
      className="arc-dock-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget && !drag) {
          api.hideArcDock().catch(() => {});
        }
      }}
    >
      {/* Left translucent curved App Dock */}
      <div className="arc-dock-shell" role="toolbar" aria-label="快捷应用 Dock">
        <div className="arc-dock-list">
          {apps.length === 0 ? (
            <div className="arc-dock-empty">无应用</div>
          ) : (
            apps.slice(0, 12).map((app) => (
              <button
                key={app.hwnd}
                type="button"
                className={`arc-dock-item ${app.onTargetDisplay ? "on-screen" : ""} ${
                  app.isMinimized ? "minimized" : ""
                }`}
                title={`${app.title}（点击切换 / 向右拖动分屏）`}
                onPointerDown={(e) => {
                  e.preventDefault();
                  setDrag({
                    app,
                    startX: e.clientX,
                    startY: e.clientY,
                    curX: e.clientX,
                    curY: e.clientY,
                    dragging: false,
                  });
                }}
              >
                {app.iconDataUrl ? (
                  <img
                    src={app.iconDataUrl}
                    alt={app.processName}
                    className="arc-dock-icon"
                    draggable={false}
                  />
                ) : (
                  <AppWindow size={22} />
                )}
                <span className="arc-dock-dot" />
              </button>
            ))
          )}
        </div>
        <button
          type="button"
          className="arc-dock-close"
          aria-label="收起 Dock"
          onClick={() => api.hideArcDock().catch(() => {})}
        >
          <X size={14} />
        </button>
      </div>

      {/* Drag-to-split overlay zones (appear when dragging an app icon) */}
      {drag?.dragging && (
        <div className="arc-split-board" aria-label="拖动分屏落点">
          {ZONES.map((z) => (
            <div
              key={z.zone}
              ref={(el) => {
                zoneRefs.current[z.zone] = el;
              }}
              className={`arc-split-zone ${z.areaClass} ${hoverZone === z.zone ? "hot" : ""}`}
            >
              {z.icon}
              <span>{z.label}</span>
            </div>
          ))}
        </div>
      )}

      {/* Floating dragged app icon ghost */}
      {drag?.dragging && (
        <div
          className="arc-drag-ghost"
          style={{
            left: drag.curX,
            top: drag.curY,
          }}
        >
          {drag.app.iconDataUrl ? (
            <img src={drag.app.iconDataUrl} alt="" className="arc-dock-icon" />
          ) : (
            <AppWindow size={24} />
          )}
          <span className="arc-drag-ghost-title">{drag.app.title}</span>
        </div>
      )}
    </div>
  );
};
