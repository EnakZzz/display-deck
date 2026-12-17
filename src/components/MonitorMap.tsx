import React from "react";
import { DisplayInfo, GROUP_COLORS } from "../types";

interface MonitorMapProps {
  displays: DisplayInfo[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  groups: Record<string, number>;
  barrierEnabled: boolean;
  activeCursorDisplayId: string | null;
  onCycleGroup: (displayId: string) => void;
}

interface BarrierSegment {
  key: string;
  orientation: "vertical" | "horizontal";
  left: number;
  top: number;
  length: number;
}

export const MonitorMap: React.FC<MonitorMapProps> = ({
  displays,
  selectedId,
  onSelect,
  groups,
  barrierEnabled,
  activeCursorDisplayId,
  onCycleGroup,
}) => {
  if (displays.length === 0) {
    return (
      <div className="map-section">
        <div className="map-canvas" style={{ display: "grid", placeItems: "center", color: "var(--text-dim)" }}>
          未检测到显示器
        </div>
      </div>
    );
  }

  const minX = Math.min(...displays.map((d) => d.bounds.x));
  const minY = Math.min(...displays.map((d) => d.bounds.y));
  const maxX = Math.max(...displays.map((d) => d.bounds.x + d.bounds.width));
  const maxY = Math.max(...displays.map((d) => d.bounds.y + d.bounds.height));

  const totalW = Math.max(1, maxX - minX);
  const totalH = Math.max(1, maxY - minY);

  // Canvas inner coordinate space (percentage-based with fixed pixel-like aspect projection)
  const canvasW = 940;
  const canvasH = 140;
  const pad = 16;
  const scale = Math.min((canvasW - pad * 2) / totalW, (canvasH - pad * 2) / totalH);

  const offsetX = (canvasW - totalW * scale) / 2;
  const offsetY = (canvasH - totalH * scale) / 2;

  const projected = displays.map((d) => {
    const left = offsetX + (d.bounds.x - minX) * scale;
    const top = offsetY + (d.bounds.y - minY) * scale;
    const width = Math.max(76, d.bounds.width * scale - 4);
    const height = Math.max(54, d.bounds.height * scale - 4);
    const group = groups[d.id] ?? 1;
    return { display: d, left: left + 2, top: top + 2, width, height, group };
  });

  // Compute visual barrier lines between adjacent displays in different groups
  const segments: BarrierSegment[] = [];
  if (barrierEnabled) {
    for (let i = 0; i < projected.length; i++) {
      for (let j = i + 1; j < projected.length; j++) {
        const a = projected[i];
        const b = projected[j];
        if (a.group === b.group) continue;

        // Check horizontal adjacency (vertical barrier wall)
        const overlapTop = Math.max(a.top, b.top);
        const overlapBottom = Math.min(a.top + a.height, b.top + b.height);
        if (overlapBottom - overlapTop > 12) {
          const gapAB = Math.abs(b.left - (a.left + a.width));
          const gapBA = Math.abs(a.left - (b.left + b.width));
          if (gapAB < 20) {
            segments.push({
              key: `v-${a.display.id}-${b.display.id}`,
              orientation: "vertical",
              left: a.left + a.width + (b.left - (a.left + a.width)) / 2 - 1.5,
              top: overlapTop - 4,
              length: overlapBottom - overlapTop + 8,
            });
          } else if (gapBA < 20) {
            segments.push({
              key: `v-${b.display.id}-${a.display.id}`,
              orientation: "vertical",
              left: b.left + b.width + (a.left - (b.left + b.width)) / 2 - 1.5,
              top: overlapTop - 4,
              length: overlapBottom - overlapTop + 8,
            });
          }
        }

        // Check vertical adjacency (horizontal barrier wall)
        const overlapLeft = Math.max(a.left, b.left);
        const overlapRight = Math.min(a.left + a.width, b.left + b.width);
        if (overlapRight - overlapLeft > 12) {
          const gapAB = Math.abs(b.top - (a.top + a.height));
          const gapBA = Math.abs(a.top - (b.top + b.height));
          if (gapAB < 20) {
            segments.push({
              key: `h-${a.display.id}-${b.display.id}`,
              orientation: "horizontal",
              left: overlapLeft - 4,
              top: a.top + a.height + (b.top - (a.top + a.height)) / 2 - 1.5,
              length: overlapRight - overlapLeft + 8,
            });
          } else if (gapBA < 20) {
            segments.push({
              key: `h-${b.display.id}-${a.display.id}`,
              orientation: "horizontal",
              left: overlapLeft - 4,
              top: b.top + b.height + (a.top - (b.top + b.height)) / 2 - 1.5,
              length: overlapRight - overlapLeft + 8,
            });
          }
        }
      }
    }
  }

  return (
    <div className="map-section">
      <div className="map-canvas" role="group" aria-label="多显示器布局">
        <div
          style={{
            position: "relative",
            width: "100%",
            height: "100%",
            maxWidth: `${canvasW}px`,
            margin: "0 auto",
            paddingTop: "9px",
          }}
        >
          {projected.map(({ display, left, top, width, height, group }) => {
            const gStyle = GROUP_COLORS[group] ?? GROUP_COLORS[1];
            const isSelected = display.id === selectedId;
            const hasCursor = display.id === activeCursorDisplayId;

            return (
              <div
                key={display.id}
                role="button"
                tabIndex={0}
                aria-pressed={isSelected}
                aria-label={`显示器 ${display.index}: ${display.name}`}
                className={`monitor-node ${isSelected ? "selected" : ""}`}
                style={{
                  left: `${(left / canvasW) * 100}%`,
                  top: `${top}px`,
                  width: `${(width / canvasW) * 100}%`,
                  height: `${height}px`,
                }}
                onClick={() => onSelect(display.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelect(display.id);
                  }
                }}
              >
                <div className="monitor-node-top">
                  <div className="row" style={{ gap: 5 }}>
                    <span className="monitor-num tabular">{display.index}</span>
                    {display.isPrimary && (
                      <span
                        title="主显示器"
                        style={{ fontSize: 10, color: "var(--accent)", fontWeight: 600 }}
                      >
                        主
                      </span>
                    )}
                    {hasCursor && <span className="cursor-beacon" title="当前鼠标所在屏" />}
                  </div>
                  <button
                    type="button"
                    className="monitor-group-pill"
                    title="点击切换鼠标隔离分组"
                    aria-label={`切换显示器 ${display.index} 的隔离分组，当前为${gStyle.label}`}
                    style={{
                      color: gStyle.color,
                      background: gStyle.bg,
                      borderColor: `${gStyle.color}55`,
                    }}
                    onClick={(e) => {
                      e.stopPropagation();
                      onCycleGroup(display.id);
                    }}
                  >
                    {gStyle.label}
                  </button>
                </div>

                <div>
                  <div className="monitor-node-name" title={display.name}>
                    {display.name}
                  </div>
                  <div className="monitor-node-meta tabular">
                    {display.physicalWidth}×{display.physicalHeight} ·{" "}
                    {Math.round(display.refreshRateHz)}Hz · {display.scalePercent}%
                  </div>
                </div>
              </div>
            );
          })}

          {segments.map((seg) => (
            <div
              key={seg.key}
              className={`barrier-line ${seg.orientation}`}
              style={
                seg.orientation === "vertical"
                  ? {
                      left: `${(seg.left / canvasW) * 100}%`,
                      top: `${seg.top}px`,
                      height: `${seg.length}px`,
                    }
                  : {
                      left: `${(seg.left / canvasW) * 100}%`,
                      top: `${seg.top}px`,
                      width: `${(seg.length / canvasW) * 100}%`,
                    }
              }
            />
          ))}
        </div>
      </div>
    </div>
  );
};
