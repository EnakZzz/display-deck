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

const MAX_VISIBLE_ON_ARC = 7;

export const ArcDockView: React.FC = () => {
  const [apps, setApps] = useState<DockAppItem[]>([]);
  const [pageOffset, setPageOffset] = useState(0);
  const [drag, setDrag] = useState<DragState | null>(null);
  const [hoverZone, setHoverZone] = useState<SplitZone | null>(null);
  const [hoveredApp, setHoveredApp] = useState<DockAppItem | null>(null);
  const [viewportH, setViewportH] = useState<number>(() => window.innerHeight || 1080);

  const zoneRefs = useRef<Record<SplitZone, HTMLDivElement | null>>({
    left: null,
    right: null,
    top: null,
    bottom: null,
    full: null,
  });

  const loadApps = useCallback(() => {
    api
      .getDockApps()
      .then((list) => {
        setApps(list);
        setPageOffset(0);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    document.documentElement.classList.add("dock-transparent");
    document.body.classList.add("dock-transparent");
    loadApps();

    const onResize = () => setViewportH(window.innerHeight || 1080);
    window.addEventListener("resize", onResize);

    let unlisten: (() => void) | undefined;
    listen("arc-dock-opened", () => {
      setViewportH(window.innerHeight || 1080);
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
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKey);
      unlisten?.();
    };
  }, [loadApps]);

  const hitTestZone = (clientX: number, clientY: number): SplitZone | null => {
    const zoneList: SplitZone[] = ["left", "right", "top", "bottom", "full"];
    for (const z of zoneList) {
      const el = zoneRefs.current[z];
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom) {
        return z;
      }
    }
    return null;
  };

  useEffect(() => {
    if (!drag) return;

    const onMove = (e: PointerEvent) => {
      const dist = Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY);
      const isDragging = drag.dragging || dist > 18;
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
        drag.dragging || Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 18;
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

  // Responsive viewport-scaled crescent geometry (scales crisply from 1080p up to 4K@100%)
  const stageH = Math.max(620, Math.min(Math.round(viewportH * 0.8), 1920));
  const scale = stageH / 760;
  const centerY = stageH / 2;
  const outerR = Math.round(stageH * 0.44);
  const iconRadius = Math.round(stageH * 0.355);
  const innerR = Math.round(stageH * 0.265);
  const centerX = -Math.round(outerR * 0.14);
  const stageW = Math.round(centerX + outerR + 40 * scale);

  const itemSize = Math.max(58, Math.min(Math.round(stageH * 0.092), 132));
  const iconImgSize = Math.round(itemSize * 0.58);
  const hubW = Math.round(46 * scale);
  const hubH = Math.round(96 * scale);
  const splitIconSize = Math.max(22, Math.round(28 * scale));
  const splitFontSize = Math.max(15, Math.round(18 * scale));

  const zones: { zone: SplitZone; label: string; icon: React.ReactNode; areaClass: string }[] = [
    { zone: "left", label: "左半屏", icon: <PanelLeft size={splitIconSize} />, areaClass: "zone-left" },
    { zone: "right", label: "右半屏", icon: <PanelRight size={splitIconSize} />, areaClass: "zone-right" },
    { zone: "top", label: "上半屏", icon: <PanelTop size={splitIconSize} />, areaClass: "zone-top" },
    { zone: "bottom", label: "下半屏", icon: <PanelBottom size={splitIconSize} />, areaClass: "zone-bottom" },
    { zone: "full", label: "全屏", icon: <Maximize2 size={splitIconSize} />, areaClass: "zone-full" },
  ];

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

  const degToRad = (d: number) => (d * Math.PI) / 180;
  const startDeg = -76;
  const endDeg = 76;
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
      {/* Large viewport-scaled translucent crescent radial App Dock */}
      <div
        className="arc-radial-stage"
        style={{ width: stageW, height: stageH }}
        role="toolbar"
        aria-label="弧形应用 Dock"
        onWheel={handleWheel}
      >
        <svg
          className="arc-crescent-svg"
          width={stageW}
          height={stageH}
          viewBox={`0 0 ${stageW} ${stageH}`}
          aria-hidden="true"
        >
          <defs>
            <linearGradient id="arcGlassGrad" x1="0%" y1="0%" x2="100%" y2="100%">
              <stop offset="0%" stopColor="rgba(16, 26, 44, 0.84)" />
              <stop offset="50%" stopColor="rgba(11, 19, 34, 0.78)" />
              <stop offset="100%" stopColor="rgba(16, 26, 44, 0.86)" />
            </linearGradient>
            <linearGradient id="arcStrokeGrad" x1="0%" y1="0%" x2="100%" y2="0%">
              <stop offset="0%" stopColor="rgba(148, 163, 184, 0.22)" />
              <stop offset="100%" stopColor="rgba(56, 189, 248, 0.62)" />
            </linearGradient>
            <filter id="arcShadow" x="-15%" y="-15%" width="145%" height="130%">
              <feDropShadow dx="10" dy="0" stdDeviation="20" floodColor="rgba(0,0,0,0.55)" />
            </filter>
          </defs>
          <path
            d={crescentPath}
            fill="url(#arcGlassGrad)"
            stroke="url(#arcStrokeGrad)"
            strokeWidth={Math.max(2, 2.2 * scale)}
            filter="url(#arcShadow)"
          />
        </svg>

        {/* Center-left semi-circle close hub */}
        <button
          type="button"
          className="arc-hub-close"
          style={{
            width: hubW,
            height: hubH,
            borderRadius: `0 ${hubH / 2}px ${hubH / 2}px 0`,
          }}
          aria-label="收起弧形 Dock"
          title="收起 Dock (Esc)"
          onClick={() => api.hideArcDock().catch(() => {})}
        >
          <X size={Math.max(18, Math.round(22 * scale))} />
        </button>

        {/* Scroll arrows when more than 7 apps are open */}
        {canScrollUp && (
          <button
            type="button"
            className="arc-scroll-btn"
            style={{
              left: pt(iconRadius, -72).x,
              top: pt(iconRadius, -72).y,
              width: Math.round(36 * scale),
              height: Math.round(36 * scale),
            }}
            aria-label="上一批应用"
            onClick={() => setPageOffset((p) => Math.max(0, p - 1))}
          >
            <ChevronUp size={Math.round(20 * scale)} />
          </button>
        )}
        {canScrollDown && (
          <button
            type="button"
            className="arc-scroll-btn"
            style={{
              left: pt(iconRadius, 72).x,
              top: pt(iconRadius, 72).y,
              width: Math.round(36 * scale),
              height: Math.round(36 * scale),
            }}
            aria-label="下一批应用"
            onClick={() =>
              setPageOffset((p) => Math.min(apps.length - MAX_VISIBLE_ON_ARC, p + 1))
            }
          >
            <ChevronDown size={Math.round(20 * scale)} />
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
              fontSize: Math.max(14, Math.round(16 * scale)),
            }}
          >
            无应用
          </div>
        ) : (
          visibleApps.map((app, i) => {
            const count = visibleApps.length;
            const span = Math.min(116, Math.max(26, (count - 1) * 19));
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
                  width: itemSize,
                  height: itemSize,
                }}
                title={`${app.title}（轻点切换 / 向右拖动分屏）`}
                onMouseEnter={() => setHoveredApp(app)}
                onMouseLeave={() =>
                  setHoveredApp((cur) => (cur?.hwnd === app.hwnd ? null : cur))
                }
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
                    style={{ width: iconImgSize, height: iconImgSize }}
                    draggable={false}
                  />
                ) : (
                  <AppWindow size={Math.round(iconImgSize * 0.85)} />
                )}
                <span
                  className="arc-radial-dot"
                  style={{
                    width: Math.max(7, Math.round(8 * scale)),
                    height: Math.max(7, Math.round(8 * scale)),
                  }}
                />
              </button>
            );
          })
        )}

        {/* Active app title pill beside the arc */}
        {hoveredApp && !drag?.dragging && (
          <div
            className="arc-hover-pill"
            style={{
              left: stageW + 12,
              fontSize: Math.max(14, Math.round(16 * scale)),
              padding: `${Math.round(8 * scale)}px ${Math.round(16 * scale)}px`,
            }}
          >
            {hoveredApp.title}
          </div>
        )}
      </div>

      {/* Drag-to-split overlay zones */}
      {drag?.dragging && (
        <div
          className="arc-split-board"
          style={{ left: stageW + 24 }}
          aria-label="拖动分屏落点"
        >
          {zones.map((z) => (
            <div
              key={z.zone}
              ref={(el) => {
                zoneRefs.current[z.zone] = el;
              }}
              className={`arc-split-zone ${z.areaClass} ${hoverZone === z.zone ? "hot" : ""}`}
              style={{ fontSize: splitFontSize }}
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
            padding: `${Math.round(10 * scale)}px ${Math.round(16 * scale)}px`,
          }}
        >
          {drag.app.iconDataUrl ? (
            <img
              src={drag.app.iconDataUrl}
              alt=""
              className="arc-dock-icon"
              style={{ width: Math.round(iconImgSize * 0.8), height: Math.round(iconImgSize * 0.8) }}
            />
          ) : (
            <AppWindow size={Math.round(iconImgSize * 0.7)} />
          )}
          <span
            className="arc-drag-ghost-title"
            style={{ fontSize: Math.max(14, Math.round(16 * scale)) }}
          >
            {drag.app.title}
          </span>
        </div>
      )}
    </div>
  );
};
