import React, { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, ScreensaverPayload } from "../types";

interface ScreensaverViewProps {
  displayId: string;
  isIdleTriggered: boolean;
}

export const ScreensaverView: React.FC<ScreensaverViewProps> = ({
  displayId,
  isIdleTriggered,
}) => {
  const [payload, setPayload] = useState<ScreensaverPayload | null>(null);
  const [now, setNow] = useState(() => new Date());
  const [slideIdx, setSlideIdx] = useState(0);
  const [showCursor, setShowCursor] = useState(false);
  const [drift, setDrift] = useState({ x: 0, y: 0 });
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const startMouseRef = useRef<{ x: number; y: number } | null>(null);
  const cursorTimer = useRef<number | null>(null);
  const mountedAt = useRef<number>(Date.now());

  useEffect(() => {
    api.getScreensaverPayload(displayId).then(setPayload).catch(() => {});
  }, [displayId]);

  // Clock tick & gentle anti-burn-in drift
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 500);
    const d = window.setInterval(() => {
      setDrift({
        x: Math.round((Math.random() - 0.5) * 48),
        y: Math.round((Math.random() - 0.5) * 32),
      });
    }, 45000);
    return () => {
      window.clearInterval(t);
      window.clearInterval(d);
    };
  }, []);

  // Slideshow timer
  useEffect(() => {
    if (!payload || payload.config.mode !== "slideshow" || payload.slideshowImages.length <= 1) {
      return;
    }
    const ms = Math.max(3, payload.config.slideshowIntervalSec) * 1000;
    const t = window.setInterval(() => {
      setSlideIdx((prev) => (prev + 1) % payload.slideshowImages.length);
    }, ms);
    return () => window.clearInterval(t);
  }, [payload]);

  // Ambient Canvas Renderer
  useEffect(() => {
    if (!payload || payload.config.mode !== "ambient" || !canvasRef.current) return;
    const canvas = canvasRef.current;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let raf = 0;
    const resize = () => {
      canvas.width = window.innerWidth;
      canvas.height = window.innerHeight;
    };
    resize();
    window.addEventListener("resize", resize);

    const theme = payload.config.ambientTheme;
    const stars = Array.from({ length: 140 }, () => ({
      x: Math.random(),
      y: Math.random(),
      z: Math.random() * 0.9 + 0.1,
    }));

    const render = (ts: number) => {
      const w = canvas.width;
      const h = canvas.height;
      const t = ts * 0.00035;

      if (theme === "starfield") {
        ctx.fillStyle = "#030712";
        ctx.fillRect(0, 0, w, h);
        for (const s of stars) {
          s.y = (s.y + s.z * 0.0008) % 1;
          const alpha = 0.25 + s.z * 0.7;
          ctx.fillStyle = `rgba(226, 232, 240, ${alpha.toFixed(2)})`;
          ctx.beginPath();
          ctx.arc(s.x * w, s.y * h, s.z * 1.8, 0, Math.PI * 2);
          ctx.fill();
        }
      } else if (theme === "minimal_grid") {
        ctx.fillStyle = "#05080f";
        ctx.fillRect(0, 0, w, h);
        const step = 48;
        const offset = (ts * 0.015) % step;
        ctx.strokeStyle = "rgba(56, 189, 248, 0.12)";
        ctx.lineWidth = 1;
        for (let x = offset; x < w; x += step) {
          ctx.beginPath();
          ctx.moveTo(x, 0);
          ctx.lineTo(x, h);
          ctx.stroke();
        }
        for (let y = offset; y < h; y += step) {
          ctx.beginPath();
          ctx.moveTo(0, y);
          ctx.lineTo(w, y);
          ctx.stroke();
        }
      } else {
        // Aurora drifting gradients
        ctx.fillStyle = "#040812";
        ctx.fillRect(0, 0, w, h);
        const blobs = [
          { x: 0.3 + Math.sin(t * 1.1) * 0.18, y: 0.4 + Math.cos(t * 0.9) * 0.18, r: 0.48, c: "rgba(14, 165, 233, 0.28)" },
          { x: 0.7 + Math.cos(t * 0.8) * 0.2, y: 0.55 + Math.sin(t * 1.2) * 0.16, r: 0.52, c: "rgba(139, 92, 246, 0.24)" },
          { x: 0.5 + Math.sin(t * 0.6) * 0.22, y: 0.3 + Math.cos(t * 1.0) * 0.15, r: 0.42, c: "rgba(16, 185, 129, 0.2)" },
        ];
        for (const b of blobs) {
          const grd = ctx.createRadialGradient(b.x * w, b.y * h, 0, b.x * w, b.y * h, b.r * Math.max(w, h));
          grd.addColorStop(0, b.c);
          grd.addColorStop(1, "rgba(0,0,0,0)");
          ctx.fillStyle = grd;
          ctx.fillRect(0, 0, w, h);
        }
      }

      raf = requestAnimationFrame(render);
    };

    raf = requestAnimationFrame(render);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", resize);
    };
  }, [payload]);

  const dismiss = () => {
    if (isIdleTriggered) {
      api.stopAllScreensavers();
    } else {
      api.stopScreensaverDisplay(displayId);
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" || isIdleTriggered) {
        dismiss();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isIdleTriggered, displayId]);

  const handleMouseMove = (e: React.MouseEvent) => {
    if (isIdleTriggered && payload?.wakeOnMouseMove) {
      if (Date.now() - mountedAt.current < 1500) return;
      if (!startMouseRef.current) {
        startMouseRef.current = { x: e.clientX, y: e.clientY };
        return;
      }
      const dist = Math.hypot(
        e.clientX - startMouseRef.current.x,
        e.clientY - startMouseRef.current.y
      );
      if (dist > 28) {
        dismiss();
      }
      return;
    }

    // Manual single-display screensaver: show subtle exit button on hover
    setShowCursor(true);
    if (cursorTimer.current) window.clearTimeout(cursorTimer.current);
    cursorTimer.current = window.setTimeout(() => setShowCursor(false), 2200);
  };

  const mode = payload?.config.mode ?? "blackout";
  const fitStyle: React.CSSProperties["objectFit"] =
    payload?.config.fitMode === "contain" ? "contain" : "cover";

  const timeText = now.toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: payload?.config.clockShowSeconds ? "2-digit" : undefined,
    hour12: false,
  });
  const dateText = now.toLocaleDateString("zh-CN", {
    year: "numeric",
    month: "long",
    day: "numeric",
    weekday: "long",
  });

  const currentSlide =
    payload?.slideshowImages && payload.slideshowImages.length > 0
      ? payload.slideshowImages[slideIdx % payload.slideshowImages.length]
      : null;

  const handleTapDismiss = () => {
    // 防止从上边缘下拉触发屏保刚抬手瞬间误关
    if (Date.now() - mountedAt.current < 450) return;
    dismiss();
  };

  return (
    <div
      className={`ss-root ${showCursor ? "show-cursor" : ""}`}
      onMouseMove={handleMouseMove}
      onClick={handleTapDismiss}
    >
      {mode === "clock" && (
        <div
          className="ss-clock"
          style={{ transform: `translate(${drift.x}px, ${drift.y}px)` }}
        >
          <div className="ss-clock-time tabular">{timeText}</div>
          {payload?.config.clockShowDate && <div className="ss-clock-date">{dateText}</div>}
        </div>
      )}

      {mode === "image" && payload?.config.imagePath && (
        <img
          className="ss-img"
          style={{ objectFit: fitStyle }}
          src={convertFileSrc(payload.config.imagePath)}
          alt="屏保图片"
        />
      )}

      {mode === "slideshow" && currentSlide && (
        <img
          key={currentSlide}
          className="ss-img"
          style={{ objectFit: fitStyle }}
          src={convertFileSrc(currentSlide)}
          alt="相册屏保"
        />
      )}

      {mode === "ambient" && (
        <canvas
          ref={canvasRef}
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%" }}
        />
      )}

      <button type="button" className="ss-exit-btn" onClick={dismiss}>
        退出屏保 (Esc)
      </button>
    </div>
  );
};
