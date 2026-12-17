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
  ChevronUp,
  ChevronDown,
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

const MAX_VISIBLE_ON_ARC = 7;

export const ArcDockView: React.FC = () => {
  const [apps, setApps] = useState<DockAppItem[]>([]);
  const [pageOffset, setPageOffset] = useState(0);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [hoverZone, setHoverZone] = useState<SplitZone | null>(null);
  const [hoveredApp, setHoveredApp] = useState<DockAppItem | null>(null);
  const zoneRefs = useRef<Record<SplitZone, HTMLDivElement | null>>({
    left: null,
    right: null,
    top: null,
    bottom: null,
    full: null,
  });

  const loadApps = useCallback(() => {
    api.getDockApps().then((list) => {
      setApps(list);
      setPageOffset(0);
    }).catch(() => {});
  }, []);

  useEffect(() => {
    document.documentElement.classList.add("dock-transparent");
    document.body.classList.add("dock-transparent");
    loadApps();

    let unlisten: (() => void) | undefined;
    listen("arc-dock-opened", () => {
      setDrag(null);
      setHoverZone(null);
      setHoveredApp(null);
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
      const wasDragging =
        drag.dragging || Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 14;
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

  // Curved semi-circular geometry anchored at left-center (0, 260) inside a 290x520 stage
  const stageH = 520;
  const centerY = stageH / 2; // 260
  const centerX = -18; // Slightly tucked into left bezel for a sleek crescent arc
  const iconRadius = 188;
  const outerR = 232;
  const innerR = 142;

  const visibleApps = apps.slice(pageOffset, pageOffset + MAX_VISIBLE_ON_ARC);
  const canScrollUp = pageOffset > 0;
  const canScrollDown = pageOffset + MAX_VISIBLE_ON_ARC < apps.length;

  const handleWheel = (e: React.WheelEvent) => {
    if (apps.length <= MAX_VISIBLE_ON_ARC) return;
    if (e.deltaY > 0 && canScrollDown) {
      setPageOffset((p) => Math.min(apps.length - MAX_VISIBLE_ON_ARC, p + 1));
    } else if (e.deltaY < 0 && canScrollUp) {
      setPageOffset((p) => Math.max(0, p - 1));
    }
  };

  // Compute SVG arc crescent path from -78° to +78°
  const degToRad = (d: number) => (d * Math.PI) / 180;
  const startDeg = -78;
  const endDeg = 78;
  const pt = (r: number, deg: number) => {
    const rad = degToRad(deg);
    return {
      x: centerX + r * Math.cos(rad),
      y: centerY + r * Math.sin(rad),
    };
  };
  const oStart = pt(outerR, startDeg);
  const oEnd = pt(outerR, endDeg);
  const iEnd = pt(innerR, endDeg);
  const iStart = pt(innerR, startDeg);

  const crescentPath = [
    `M ${oStart.x.toFixed(1)} ${oStart.y.toFixed(1)}`,
    `A ${outerR} ${outerR} 0 0 1 ${oEnd.x.toFixed(1)} ${oEnd.y.toFixed(1)}`,
    `L ${iEnd.x.toFixed(1)} ${iEnd.y.toFixed(1)}`,
    `A ${innerR} ${innerR} 0 0 0 ${iStart.x.toFixed(1)} ${iStart.y.toFixed(1)}`,
    "Z",
  ].join(" ");

  return (
    <div
      className="arc-dock-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget && !drag) {
          api.hideArcDock().catch(() => {});
        }
      }}
    >
      {/* True curved crescent / semi-circular radial App Dock */}
      <div
        className="arc-radial-stage"
        role="toolbar"
        aria-label="弧形应用 Dock"
        onWheel={handleWheel}
      >
        {/* Translucent frosted crescent track */}
        <svg
          className="arc-crescent-svg"
          width="280"
          height={stageH}
          viewBox={`0 0 280 ${stageH}`}
          aria-hidden="true"
        >
          <defs>
            <linearGradient id="arcGlassGrad" x1="0%" y1="0%" x2="100%" y2="100%">
              <stop offset="0%" stopColor="rgba(18, 28, 45, 0.80)" />
              <stop offset="50%" stopColor="rgba(13, 21, 35, 0.72)" />
              <stop offset="100%" stopColor="rgba(18, 28, 45, 0.82)" />
            </linearGradient>
            <linearGradient id="arcStrokeGrad" x1="0%" y1="0%" x2="100%" y2="0%">
              <stop offset="0%" stopColor="rgba(148, 163, 184, 0.16)" />
              <stop offset="100%" stopColor="rgba(56, 189, 248, 0.45)" />
            </linearGradient>
            <filter id="arcShadow" x="-15%" y="-15%" width="140%" height="130%">
              <feDropShadow dx="6" dy="0" stdDeviation="14" floodColor="rgba(0,0,0,0.48)" />
            </filter>
          </defs>
          <path
            d={crescentPath}
            fill="url(#arcGlassGrad)"
            stroke="url(#arcStrokeGrad)"
            strokeWidth="1.5"
            filter="url(#arcShadow)"
          />
        </svg>

        {/* Center-left semi-circle close hub */}
        <button
          type="button"
          className="arc-hub-close"
          aria-label="收起弧形 Dock"
          title="收起 Dock (Esc)"
          onClick={() => api.hideArcDock().catch(() => {})}
        >
          <X size={16} />
        </button>

        {/* Optional scroll arrows when more than 7 apps are open */}
        {canScrollUp && (
          <button
            type="button"
            className="arc-scroll-btn"
            style={{
              left: pt(iconRadius, -74).x,
              top: pt(iconRadius, -74).y,
            }}
            aria-label="上一批应用"
            onClick={() => setPageOffset((p) => Math.max(0, p - 1))}
          >
            <ChevronUp size={14} />
          </button>
        )}
        {canScrollDown && (
          <button
            type="button"
            className="arc-scroll-btn"
            style={{
              left: pt(iconRadius, 74).x,
              top: pt(iconRadius, 74).y,
            }}
            aria-label="下一批应用"
            onClick={() =>
              setPageOffset((p) => Math.min(apps.length - MAX_VISIBLE_ON_ARC, p + 1))
            }
          >
            <ChevronDown size={14} />
          </button>
        )}

        {/* App icons positioned along the circular arc */}
        {visibleApps.length === 0 ? (
          <div
            className="arc-dock-empty"
            style={{
              position: "absolute",
              left: centerX + iconRadius,
              top: centerY,
              transform: "translate(-50%, -50%)",
            }}
          >
            无应用
          </div>
        ) : (
          visibleApps.map((app, i) => {
            const count = visibleApps.length;
            const span = Math.min(116, Math.max(24, (count - 1) * 20));
            const angleDeg =
              count === 1 ? 0 : -span / 2 + (i * span) / (count - 1);
            const pos = pt(iconRadius, angleDeg);
            return (
              <button
                key={app.hwnd}
                type="button"
                className={`arc-radial-item ${app.onTargetDisplay ? "on-screen" : ""} ${
                  app.isMinimized ? "minimized" : ""
                }`}
                style={{
                  left: pos.x,
                  top: pos.y,
                }}
                title={`${app.title}（轻点切换 / 向右拖动分屏）`}
                onMouseEnter={() => setHoveredApp(app)}
                onMouseLeave={() => setHoveredApp((cur) => (cur?.hwnd === app.hwnd ? null : cur))}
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
                <span className="arc-radial-dot" />
              </button>
            );
          })
        )}

        {/* Active app title pill beside the arc */}
        {hoveredApp && !drag?.dragging && (
          <div className="arc-hover-pill">
            {hoveredApp.title}
          </div>
        )}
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
