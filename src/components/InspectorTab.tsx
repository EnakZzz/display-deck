import React, { useEffect, useRef, useState } from "react";
import {
  Sun,
  Contrast,
  Volume2,
  VolumeX,
  Hand,
  PenTool,
  Info,
  Sparkles,
  Check,
  RotateCcw,
} from "lucide-react";
import { api, DisplayInfo } from "../types";
import { GamutChart } from "./GamutChart";

interface InspectorTabProps {
  display: DisplayInfo;
  onDisplaysUpdated: (next: DisplayInfo[]) => void;
  onNotify: (msg: string) => void;
}

interface PendingModeRevert {
  displayId: string;
  prevWidth: number;
  prevHeight: number;
  prevHz: number;
  newWidth: number;
  newHeight: number;
  newHz: number;
  secondsLeft: number;
}

export const InspectorTab: React.FC<InspectorTabProps> = ({
  display,
  onDisplaysUpdated,
  onNotify,
}) => {
  const [brightness, setBrightness] = useState<number>(display.brightness.current ?? 50);
  const [contrast, setContrast] = useState<number>(display.brightness.contrastCurrent ?? 50);
  const [volume, setVolume] = useState<number>(display.audio.volumePercent ?? 50);
  const [muted, setMuted] = useState<boolean>(display.audio.muted ?? false);

  const curResKey = `${display.physicalWidth}x${display.physicalHeight}`;
  const curHzInt = Math.round(display.refreshRateHz);
  const [selectedRes, setSelectedRes] = useState<string>(curResKey);
  const [selectedHz, setSelectedHz] = useState<number>(curHzInt);
  const [applyingMode, setApplyingMode] = useState(false);
  const [applyingScale, setApplyingScale] = useState<number | null>(null);
  const [pendingRevert, setPendingRevert] = useState<PendingModeRevert | null>(null);

  const brightTimer = useRef<number | null>(null);
  const contrastTimer = useRef<number | null>(null);
  const volTimer = useRef<number | null>(null);

  useEffect(() => {
    setBrightness(display.brightness.current ?? 50);
    setContrast(display.brightness.contrastCurrent ?? 50);
    setVolume(display.audio.volumePercent ?? 50);
    setMuted(display.audio.muted ?? false);
  }, [
    display.id,
    display.brightness.current,
    display.brightness.contrastCurrent,
    display.audio.volumePercent,
    display.audio.muted,
  ]);

  useEffect(() => {
    setSelectedRes(`${display.physicalWidth}x${display.physicalHeight}`);
    setSelectedHz(Math.round(display.refreshRateHz));
  }, [display.id, display.physicalWidth, display.physicalHeight, display.refreshRateHz]);

  // 15-second safe auto-rollback countdown after switching resolution/Hz
  useEffect(() => {
    if (!pendingRevert) return;
    if (pendingRevert.secondsLeft <= 0) {
      const rev = pendingRevert;
      setPendingRevert(null);
      api
        .setDisplayMode(rev.displayId, rev.prevWidth, rev.prevHeight, rev.prevHz)
        .then((list) => {
          onDisplaysUpdated(list);
          onNotify(`已自动恢复 ${rev.prevWidth}×${rev.prevHeight} @ ${rev.prevHz}Hz`);
        })
        .catch(() => {});
      return;
    }
    const t = window.setTimeout(() => {
      setPendingRevert((cur) =>
        cur ? { ...cur, secondsLeft: cur.secondsLeft - 1 } : null
      );
    }, 1000);
    return () => window.clearTimeout(t);
  }, [pendingRevert, onDisplaysUpdated, onNotify]);

  const activeModeObj =
    display.availableModes.find((m) => `${m.width}x${m.height}` === selectedRes) ??
    display.availableModes[0];
  const hzOptions = activeModeObj?.refreshRates ?? [curHzInt];

  const handleResSelect = (key: string) => {
    setSelectedRes(key);
    const mode = display.availableModes.find((m) => `${m.width}x${m.height}` === key);
    if (mode && mode.refreshRates.length > 0 && !mode.refreshRates.includes(selectedHz)) {
      setSelectedHz(mode.refreshRates[0]);
    }
  };

  const modeDirty =
    activeModeObj != null &&
    (activeModeObj.width !== display.physicalWidth ||
      activeModeObj.height !== display.physicalHeight ||
      Math.abs(selectedHz - curHzInt) >= 1);

  const handleApplyMode = async () => {
    if (!activeModeObj) return;
    const prevW = display.physicalWidth;
    const prevH = display.physicalHeight;
    const prevHz = curHzInt;
    setApplyingMode(true);
    try {
      const updated = await api.setDisplayMode(
        display.id,
        activeModeObj.width,
        activeModeObj.height,
        selectedHz
      );
      onDisplaysUpdated(updated);
      setPendingRevert({
        displayId: display.id,
        prevWidth: prevW,
        prevHeight: prevH,
        prevHz,
        newWidth: activeModeObj.width,
        newHeight: activeModeObj.height,
        newHz: selectedHz,
        secondsLeft: 15,
      });
    } catch (e) {
      onNotify(`切换分辨率失败: ${e}`);
    } finally {
      setApplyingMode(false);
    }
  };

  const handleRevertNow = async () => {
    if (!pendingRevert) return;
    const rev = pendingRevert;
    setPendingRevert(null);
    try {
      const updated = await api.setDisplayMode(
        rev.displayId,
        rev.prevWidth,
        rev.prevHeight,
        rev.prevHz
      );
      onDisplaysUpdated(updated);
      onNotify(`已恢复 ${rev.prevWidth}×${rev.prevHeight} @ ${rev.prevHz}Hz`);
    } catch (e) {
      onNotify(`恢复失败: ${e}`);
    }
  };

  const handleApplyScale = async (scalePct: number) => {
    if (scalePct === display.scalePercent || applyingScale !== null) return;
    setApplyingScale(scalePct);
    try {
      const updated = await api.setDisplayScale(display.id, scalePct);
      onDisplaysUpdated(updated);
      onNotify(`显示器 #${display.index} 缩放已设为 ${scalePct}%`);
    } catch (e) {
      onNotify(`缩放设置失败: ${e}`);
    } finally {
      setApplyingScale(null);
    }
  };

  const handleBrightnessChange = (val: number) => {
    setBrightness(val);
    if (brightTimer.current) window.clearTimeout(brightTimer.current);
    brightTimer.current = window.setTimeout(() => {
      api.setBrightness(display.id, val).catch((e) => onNotify(`亮度调整失败: ${e}`));
    }, 65);
  };

  const handleContrastChange = (val: number) => {
    setContrast(val);
    if (contrastTimer.current) window.clearTimeout(contrastTimer.current);
    contrastTimer.current = window.setTimeout(() => {
      api.setContrast(display.id, val).catch((e) => onNotify(`对比度调整失败: ${e}`));
    }, 65);
  };

  const handleVolumeChange = (val: number) => {
    setVolume(val);
    if (!display.audio.endpointId) return;
    if (volTimer.current) window.clearTimeout(volTimer.current);
    volTimer.current = window.setTimeout(() => {
      api
        .setAudioVolume(display.id, display.audio.endpointId!, val, muted)
        .catch((e) => onNotify(`音量调整失败: ${e}`));
    }, 50);
  };

  const handleToggleMute = () => {
    if (!display.audio.endpointId) return;
    const next = !muted;
    setMuted(next);
    api
      .setAudioVolume(display.id, display.audio.endpointId, volume, next)
      .catch((e) => onNotify(`静音切换失败: ${e}`));
  };

  const logicalW = Math.round((display.physicalWidth * 100) / Math.max(100, display.scalePercent));
  const logicalH = Math.round((display.physicalHeight * 100) / Math.max(100, display.scalePercent));

  return (
    <div className="stack">
      {/* Live Hardware Controls & Capabilities */}
      <div className="card">
        <div className="row-between wrap" style={{ marginBottom: 12 }}>
          <div className="row" style={{ gap: 8 }}>
            <span style={{ fontSize: 15, fontWeight: 600 }}>
              #{display.index} {display.name}
            </span>
            {display.isPrimary && <span className="badge badge-accent">主屏</span>}
            <span className="badge">{display.connectionType}</span>
          </div>

          <div className="row wrap" style={{ gap: 6 }}>
            <span className={`badge ${display.brightness.supported ? "badge-ok" : ""}`}>
              <Sun size={12} />
              {display.brightness.supported ? display.brightness.method : "亮度不可调"}
              {!display.brightness.supported && (
                <span className="info-tip" title="外接显示器需在机身 OSD 菜单中开启 DDC/CI">
                  <Info size={11} />
                </span>
              )}
            </span>

            <span className={`badge ${display.audio.supported ? "badge-ok" : ""}`}>
              <Volume2 size={12} />
              {display.audio.isActive
                ? "音频已启用"
                : display.audio.supported
                  ? "支持音频接口"
                  : "无音频接口"}
            </span>

            <span className={`badge ${display.touch.supported ? "badge-ok" : ""}`}>
              <Hand size={12} />
              {display.touch.supported
                ? `触摸 (${display.touch.maxContacts} 点)`
                : "不支持触摸"}
            </span>

            {display.touch.penSupported && (
              <span className="badge badge-accent">
                <PenTool size={12} />
                手写笔
              </span>
            )}

            {(display.hdrSupported || display.hdrEnabled) && (
              <span className={`badge ${display.hdrEnabled ? "badge-warn" : ""}`}>
                <Sparkles size={12} />
                {display.hdrEnabled ? "HDR 已开启" : "支持 HDR"}
              </span>
            )}
          </div>
        </div>

        <div className="stack" style={{ gap: 9 }}>
          <div className="slider-row">
            <label htmlFor="brightness-slider" className="slider-label">
              <Sun size={14} /> 亮度
            </label>
            <input
              id="brightness-slider"
              type="range"
              min={0}
              max={100}
              value={brightness}
              disabled={!display.brightness.supported}
              className="range-input"
              onChange={(e) => handleBrightnessChange(Number(e.target.value))}
            />
            <span className="slider-value tabular">
              {display.brightness.supported ? `${brightness}%` : "—"}
            </span>
          </div>

          {display.brightness.contrastSupported && (
            <div className="slider-row">
              <label htmlFor="contrast-slider" className="slider-label">
                <Contrast size={14} /> 对比度
              </label>
              <input
                id="contrast-slider"
                type="range"
                min={0}
                max={100}
                value={contrast}
                className="range-input"
                onChange={(e) => handleContrastChange(Number(e.target.value))}
              />
              <span className="slider-value tabular">{contrast}%</span>
            </div>
          )}

          {display.audio.isActive && display.audio.endpointId && (
            <div className="slider-row">
              <button
                type="button"
                className="btn btn-sm"
                style={{ justifySelf: "start", height: 24, padding: "0 7px" }}
                onClick={handleToggleMute}
                aria-label={muted ? "取消静音" : "静音"}
              >
                {muted ? <VolumeX size={13} /> : <Volume2 size={13} />}
                <span>音量</span>
              </button>
              <input
                id="audio-slider"
                type="range"
                min={0}
                max={100}
                value={volume}
                className="range-input"
                aria-label="显示器音量"
                onChange={(e) => handleVolumeChange(Number(e.target.value))}
              />
              <span className="slider-value tabular">{muted ? "静音" : `${volume}%`}</span>
            </div>
          )}
        </div>
      </div>

      {/* Resolution, Refresh Rate & Scaling Controls */}
      <div className="card">
        <div className="card-title">分辨率与缩放</div>

        {pendingRevert && pendingRevert.displayId === display.id && (
          <div
            className="row-between wrap"
            style={{
              marginBottom: 12,
              padding: "8px 10px",
              borderRadius: "var(--radius-sm)",
              background: "var(--warn-soft)",
              border: "1px solid rgba(251, 191, 36, 0.35)",
              color: "var(--warn)",
            }}
          >
            <span className="tabular" style={{ fontSize: 12, fontWeight: 500 }}>
              已切换为 {pendingRevert.newWidth}×{pendingRevert.newHeight} @ {pendingRevert.newHz}Hz，
              {pendingRevert.secondsLeft}s 后自动恢复
            </span>
            <div className="row" style={{ gap: 6 }}>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                onClick={() => {
                  setPendingRevert(null);
                  onNotify("已保留新显示模式");
                }}
              >
                <Check size={12} />
                <span>保留</span>
              </button>
              <button
                type="button"
                className="btn btn-sm btn-danger"
                onClick={handleRevertNow}
              >
                <RotateCcw size={12} />
                <span>恢复</span>
              </button>
            </div>
          </div>
        )}

        <div className="row wrap" style={{ gap: 14 }}>
          <div className="row" style={{ gap: 8 }}>
            <label
              htmlFor="resolution-select"
              style={{ fontSize: 12, color: "var(--text-muted)" }}
            >
              分辨率
            </label>
            <select
              id="resolution-select"
              className="select tabular"
              style={{ minWidth: 168 }}
              value={selectedRes}
              disabled={display.availableModes.length === 0 || applyingMode}
              onChange={(e) => handleResSelect(e.target.value)}
            >
              {display.availableModes.length === 0 ? (
                <option value={curResKey}>
                  {display.physicalWidth} × {display.physicalHeight}
                </option>
              ) : (
                display.availableModes.map((m) => {
                  const key = `${m.width}x${m.height}`;
                  return (
                    <option key={key} value={key}>
                      {m.width} × {m.height}
                      {m.isNative ? " (原生)" : ""}
                    </option>
                  );
                })
              )}
            </select>
          </div>

          <div className="row" style={{ gap: 8 }}>
            <label
              htmlFor="refresh-rate-select"
              style={{ fontSize: 12, color: "var(--text-muted)" }}
            >
              刷新率
            </label>
            <select
              id="refresh-rate-select"
              className="select tabular"
              style={{ minWidth: 96 }}
              value={selectedHz}
              disabled={applyingMode}
              onChange={(e) => setSelectedHz(Number(e.target.value))}
            >
              {(hzOptions.includes(selectedHz)
                ? hzOptions
                : [selectedHz, ...hzOptions].sort((a, b) => b - a)
              ).map((hz) => (
                <option key={hz} value={hz}>
                  {hz} Hz
                </option>
              ))}
            </select>
          </div>

          <button
            type="button"
            className={`btn btn-sm ${modeDirty ? "btn-primary" : ""}`}
            disabled={!modeDirty || applyingMode}
            onClick={handleApplyMode}
          >
            <Check size={12} />
            <span>{applyingMode ? "应用中..." : "应用模式"}</span>
          </button>

          <div className="row" style={{ gap: 8, marginLeft: "auto" }}>
            <label
              htmlFor="scale-select"
              style={{ fontSize: 12, color: "var(--text-muted)" }}
            >
              缩放
            </label>
            <select
              id="scale-select"
              className="select tabular"
              style={{ minWidth: 112 }}
              value={applyingScale ?? display.scalePercent}
              disabled={applyingScale !== null}
              onChange={(e) => handleApplyScale(Number(e.target.value))}
            >
              {(display.availableScales.includes(display.scalePercent)
                ? display.availableScales
                : [...display.availableScales, display.scalePercent].sort((a, b) => a - b)
              ).map((pct) => (
                <option key={pct} value={pct}>
                  {pct}%{display.recommendedScalePercent === pct ? " (推荐)" : ""}
                </option>
              ))}
            </select>
          </div>
        </div>
      </div>

      {/* Hardware Specs Grid */}
      <div className="grid-2">
        <div className="card">
          <div className="card-title">显示与时序</div>
          <div className="spec-list">
            <div className="spec-item">
              <span className="spec-label">物理分辨率</span>
              <span className="spec-val tabular">
                {display.physicalWidth} × {display.physicalHeight}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">缩放与逻辑像素</span>
              <span className="spec-val tabular">
                {display.scalePercent}% ({logicalW} × {logicalH})
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">刷新率</span>
              <span className="spec-val tabular">{display.refreshRateHz.toFixed(2)} Hz</span>
            </div>
            <div className="spec-item">
              <span className="spec-label">屏幕比例 / 方向</span>
              <span className="spec-val tabular">
                {display.aspectRatio} · {display.orientation}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">位深与色彩格式</span>
              <span className="spec-val tabular">
                {display.bitsPerChannel ? `${display.bitsPerChannel}-bit` : "—"} ·{" "}
                {display.colorEncoding ?? "RGB"}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">虚拟桌面坐标</span>
              <span className="spec-val tabular">
                ({display.bounds.x}, {display.bounds.y})
              </span>
            </div>
          </div>
        </div>

        <div className="card">
          <div className="card-title">物理与识别</div>
          <div className="spec-list">
            <div className="spec-item">
              <span className="spec-label">对角尺寸 / PPI</span>
              <span className="spec-val tabular">
                {display.diagonalInches ? `${display.diagonalInches.toFixed(1)}"` : "—"}
                {display.ppi ? ` · ${Math.round(display.ppi)} PPI` : ""}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">有效面板尺寸</span>
              <span className="spec-val tabular">
                {display.physicalWidthMm && display.physicalHeightMm
                  ? `${display.physicalWidthMm} × ${display.physicalHeightMm} mm`
                  : "—"}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">制造商 / 代码</span>
              <span className="spec-val">
                {display.manufacturer} ({display.manufacturerCode} · {display.productCode})
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">序列号 / 生产日期</span>
              <span className="spec-val tabular" title={display.serialNumber ?? undefined}>
                {display.serialNumber ?? "—"}
                {display.manufactureYear
                  ? ` · ${display.manufactureYear}${
                      display.manufactureWeek ? `W${display.manufactureWeek}` : ""
                    }`
                  : ""}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">音频端点</span>
              <span className="spec-val" title={display.audio.endpointName ?? undefined}>
                {display.audio.endpointName ??
                  (display.audio.edidBasicAudio ? "EDID 音频（未激活）" : "无")}
              </span>
            </div>
            <div className="spec-item">
              <span className="spec-label">ICC / HDR 白电平</span>
              <span className="spec-val" title={display.iccProfile ?? undefined}>
                {display.iccProfile ?? "系统默认"}
                {display.sdrWhiteLevelNits ? ` · ${display.sdrWhiteLevelNits} nits` : ""}
              </span>
            </div>
          </div>
        </div>
      </div>

      {/* Gamut & Chromaticity */}
      <div className="card">
        <div className="card-title">
          <span>色域覆盖</span>
          <span
            className="info-tip"
            title="基于显示器底层 EDID CIE 1931 色度坐标实时计算多边形交集覆盖率"
          >
            <Info size={13} />
          </span>
        </div>
        {display.gamut ? (
          <GamutChart gamut={display.gamut} />
        ) : (
          <div style={{ color: "var(--text-dim)", fontSize: 12 }}>
            该显示器未上报 EDID 色度坐标
          </div>
        )}
      </div>
    </div>
  );
};
