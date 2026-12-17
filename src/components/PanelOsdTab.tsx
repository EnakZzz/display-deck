import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  RefreshCw,
  Sun,
  Contrast,
  Volume2,
  VolumeX,
  Crosshair,
  Flame,
  Zap,
  RotateCcw,
  ChevronDown,
  Info,
} from "lucide-react";
import { api, EhomeweiStatus, HostHardwareInfo } from "../types";

interface PanelOsdTabProps {
  hostInfo?: HostHardwareInfo | null;
  onNotify: (msg: string) => void;
  onDisplaysMayHaveChanged?: () => void;
  platformOs: string;
}

const PAGE = { main: 1, color: 2, hdr: 3, aspect: 4 } as const;
const ITEM = {
  rotation180: 1,
  sight: 2,
  dcr: 3,
  reset: 4,
  port: 5,
  autoPort: 6,
  mute: 7,
  displayMode: 8,
  volume: 9,
  brightness: 10,
  contrast: 11,
  colorMode: 1,
  hue: 2,
  saturation: 3,
  language: 1,
  hdrSwitch: 2,
  music: 3,
  eyeshield: 4,
  text: 5,
  aspectRatio: 2,
  freeSync: 3,
} as const;

const SIGHT_LABELS = ["关闭", "样式 1", "样式 2", "样式 3", "样式 4", "样式 5", "样式 6"];

export const PanelOsdTab: React.FC<PanelOsdTabProps> = ({
  hostInfo,
  onNotify,
  onDisplaysMayHaveChanged,
  platformOs,
}) => {
  const busyRef = useRef(false);
  const pollingRef = useRef(false);
  const draggingRef = useRef(false);
  const [status, setStatus] = useState<EhomeweiStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [lastError, setLastError] = useState<string | null>(null);

  // 滑条本地值（松手/键盘抬起时提交，避免拖拽期间连续发 HID 写导致排队）
  const [brightness, setBrightness] = useState(50);
  const [contrast, setContrast] = useState(50);
  const [volume, setVolume] = useState(50);
  const [hue, setHue] = useState(50);
  const [saturation, setSaturation] = useState(50);

  const syncSliders = (st: EhomeweiStatus | null) => {
    const s = st?.state;
    if (!s) return;
    setBrightness(s.brightness);
    setContrast(s.contrast);
    setVolume(s.volume);
    setHue(s.hue);
    setSaturation(s.saturation);
  };

  const refresh = useCallback(async () => {
    setLoading(true);
    setLastError(null);
    try {
      const res = await api.getEhomeweiStatus();
      setStatus(res);
      syncSliders(res);
      if (res.error) setLastError(res.error);
    } catch (e) {
      const msg = String(e);
      setLastError(msg);
      onNotify(`读取 EHOMEWEI 状态失败: ${msg}`);
    } finally {
      setLoading(false);
    }
  }, [onNotify]);

  useEffect(() => {
    refresh();
  }, [refresh]);

  // 窗口重新聚焦时静默同步一次，避免定时轮询干扰面板，同时切回窗口即可看到机身 OSD 的改动
  useEffect(() => {
    const onFocus = async () => {
      if (busyRef.current || pollingRef.current || draggingRef.current) return;
      pollingRef.current = true;
      try {
        const res = await api.getEhomeweiStatus();
        if (!busyRef.current && !draggingRef.current) {
          setStatus(res);
          syncSliders(res);
          if (!res.error) setLastError(null);
        }
      } catch {
        // 忽略偶发错误
      } finally {
        pollingRef.current = false;
      }
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  const applyItem = async (
    page: number,
    item: number,
    value: number,
    opts?: { confirmText?: string; key?: string; toast?: string }
  ) => {
    if (opts?.confirmText && !window.confirm(opts.confirmText)) return;
    const key = opts?.key ?? `${page}:${item}`;
    if (busyRef.current) return;
    busyRef.current = true;
    setBusyKey(key);
    setLastError(null);
    try {
      const res = await api.setEhomeweiItem(page, item, value, !!opts?.confirmText);
      setStatus(res);
      syncSliders(res);
      if (res.error) setLastError(res.error);
      if (page === PAGE.hdr && item === ITEM.hdrSwitch) {
        onDisplaysMayHaveChanged?.();
      }
      if (opts?.toast) onNotify(opts.toast);
    } catch (e) {
      const msg = String(e);
      setLastError(msg);
      syncSliders(status);
      onNotify(`面板写入失败: ${msg}`);
    } finally {
      busyRef.current = false;
      setBusyKey(null);
    }
  };

  const disabled = loading || busyKey !== null;
  const s = status?.state ?? null;
  const connected = !!status?.connected && !!s;

  if (!status) {
    return (
      <div className="card" style={{ display: "grid", placeItems: "center", minHeight: 180 }}>
        <div className="row" style={{ color: "var(--text-muted)" }}>
          <RefreshCw size={14} className={loading ? "spin" : ""} />
          <span>正在读取面板…</span>
        </div>
      </div>
    );
  }

  return (
    <div className="stack">
      <div className="card">
        <div className="row-between wrap">
          <div className="row wrap" style={{ gap: 8 }}>
            <span style={{ fontSize: 15, fontWeight: 600 }}>
              {status.model ? `EHOMEWEI ${status.model}` : "EHOMEWEI 面板"}
            </span>
            {status.connected ? (
              <span className="badge badge-ok">USB HID 已连接</span>
            ) : (
              <span className="badge badge-warn">未连接</span>
            )}
            {status.magic && <span className="badge">{status.magic}</span>}
            {status.deviceType && (
              <span className="badge tabular">类型 {status.deviceType.join(" / ")}</span>
            )}
            {s && (
              <span
                className={`badge ${s.hdrStatus === 1 ? "badge-accent" : ""}`}
                title={`设备上报 hdrSwitch=${s.hdrSwitch}（0 开 / 1 关 / 2 自动），hdrStatus=${s.hdrStatus}（1 生效）`}
              >
                HDR {s.hdrStatus === 1 ? "生效中" : "关"}
              </span>
            )}
          </div>
          <button
            type="button"
            className="btn btn-sm"
            onClick={refresh}
            disabled={loading || busyKey !== null}
          >
            <RefreshCw size={12} className={loading ? "spin" : ""} />
            <span>刷新</span>
          </button>
        </div>

        {!status.platformSupported && (
          <div style={{ marginTop: 12, color: "var(--text-muted)", fontSize: 12 }}>
            {platformOs === "macos"
              ? "EHOMEWEI 私有 HID（0xEE/0xEF）控制目前仅在 Windows 版本提供；macOS 可继续使用 DDC/CI 的亮度与对比度。"
              : "当前系统不支持 EHOMEWEI 私有 HID 通道。"}
          </div>
        )}

        {!status.connected && status.platformSupported && (
          <div
            style={{
              marginTop: 12,
              padding: "10px 12px",
              borderRadius: "var(--radius-sm)",
              background: "var(--warn-soft)",
              border: "1px solid rgba(251, 191, 36, 0.28)",
              color: "var(--warn)",
              fontSize: 12,
            }}
          >
            <div>
              {lastError ??
                "未检测到 EHOMEWEI 私有接口。请确认显示器已通过 USB 数据线连接到本机。"}
            </div>
            {hostInfo && hostInfo.usbIssues.length > 0 && (
              <div style={{ marginTop: 6, fontWeight: 600 }}>
                检测到系统 USB 异常：{hostInfo.usbIssues.map((u) => u.name).join(" / ")}
                —— 请先给便携屏接独立 PD 供电，全部拔线断电 10 秒后重插再点「刷新」。
              </div>
            )}
          </div>
        )}

        {lastError && connected && (
          <div
            style={{
              marginTop: 12,
              padding: "8px 10px",
              borderRadius: "var(--radius-sm)",
              background: "var(--danger-soft)",
              border: "1px solid rgba(248, 113, 113, 0.3)",
              color: "var(--danger)",
              fontSize: 12,
            }}
          >
            {lastError}
          </div>
        )}
      </div>

      {!connected && status.platformSupported && (
        <div className="card" style={{ color: "var(--text-muted)", fontSize: 12 }}>
          <div className="row" style={{ gap: 8 }}>
            <Info size={13} />
            <span>
              需要同时连接 HDMI（画面）与 USB 数据线（控制），插好后点击右上角「刷新」重新探测。
            </span>
          </div>
        </div>
      )}

      {connected && s && (
        <>
          <div className="grid-2">
            {/* 亮度 / 对比度 / 音量 */}
            <div className="card">
              <div className="card-title">亮度、对比度与音量</div>
              <div className="stack" style={{ gap: 10 }}>
                <div className="slider-row">
                  <label htmlFor="ehw-brightness" className="slider-label">
                    <Sun size={13} /> 亮度
                  </label>
                  <input
                    id="ehw-brightness"
                    type="range"
                    min={0}
                    max={100}
                    value={brightness}
                    disabled={disabled}
                    className="range-input"
                    onPointerDown={() => {
                      draggingRef.current = true;
                    }}
                    onChange={(e) => setBrightness(Number(e.target.value))}
                    onPointerUp={(e) => {
                      draggingRef.current = false;
                      const val = Number(e.currentTarget.value);
                      if (val !== s.brightness)
                        applyItem(PAGE.main, ITEM.brightness, val, { key: "brightness" });
                    }}
                    onKeyUp={(e) => {
                      const val = Number(e.currentTarget.value);
                      if (val !== s.brightness)
                        applyItem(PAGE.main, ITEM.brightness, val, { key: "brightness" });
                    }}
                  />
                  <span className="slider-value tabular">{brightness}%</span>
                </div>

                <div className="slider-row">
                  <label htmlFor="ehw-contrast" className="slider-label">
                    <Contrast size={13} /> 对比度
                  </label>
                  <input
                    id="ehw-contrast"
                    type="range"
                    min={0}
                    max={100}
                    value={contrast}
                    disabled={disabled}
                    className="range-input"
                    onPointerDown={() => {
                      draggingRef.current = true;
                    }}
                    onChange={(e) => setContrast(Number(e.target.value))}
                    onPointerUp={(e) => {
                      draggingRef.current = false;
                      const val = Number(e.currentTarget.value);
                      if (val !== s.contrast)
                        applyItem(PAGE.main, ITEM.contrast, val, { key: "contrast" });
                    }}
                    onKeyUp={(e) => {
                      const val = Number(e.currentTarget.value);
                      if (val !== s.contrast)
                        applyItem(PAGE.main, ITEM.contrast, val, { key: "contrast" });
                    }}
                  />
                  <span className="slider-value tabular">{contrast}%</span>
                </div>

                <div className="slider-row">
                  <button
                    type="button"
                    className="btn btn-sm"
                    style={{ justifySelf: "start", height: 24, padding: "0 7px" }}
                    disabled={disabled}
                    onClick={() =>
                      applyItem(PAGE.main, ITEM.mute, s.mute ? 0 : 1, { key: "mute" })
                    }
                    aria-label={s.mute ? "取消静音" : "静音"}
                  >
                    {s.mute ? <VolumeX size={13} /> : <Volume2 size={13} />}
                    <span>{s.mute ? "已静音" : "音量"}</span>
                  </button>
                  <input
                    id="ehw-volume"
                    type="range"
                    min={0}
                    max={100}
                    value={volume}
                    disabled={disabled}
                    className="range-input"
                    aria-label="面板音量"
                    onPointerDown={() => {
                      draggingRef.current = true;
                    }}
                    onChange={(e) => setVolume(Number(e.target.value))}
                    onPointerUp={(e) => {
                      draggingRef.current = false;
                      const val = Number(e.currentTarget.value);
                      if (val !== s.volume)
                        applyItem(PAGE.main, ITEM.volume, val, { key: "volume" });
                    }}
                    onKeyUp={(e) => {
                      const val = Number(e.currentTarget.value);
                      if (val !== s.volume)
                        applyItem(PAGE.main, ITEM.volume, val, { key: "volume" });
                    }}
                  />
                  <span className="slider-value tabular">
                    {s.mute ? "静音" : `${volume}%`}
                  </span>
                </div>
              </div>
            </div>

            {/* 色彩：色调 / 饱和度 + RGB 只读 */}
            <div className="card">
              <div className="card-title">色调与饱和度</div>
              <div className="stack" style={{ gap: 10 }}>
                <div className="slider-row">
                  <label htmlFor="ehw-hue" className="slider-label">
                    色调
                  </label>
                  <input
                    id="ehw-hue"
                    type="range"
                    min={0}
                    max={100}
                    value={hue}
                    disabled={disabled}
                    className="range-input"
                    onPointerDown={() => {
                      draggingRef.current = true;
                    }}
                    onChange={(e) => setHue(Number(e.target.value))}
                    onPointerUp={(e) => {
                      draggingRef.current = false;
                      const val = Number(e.currentTarget.value);
                      if (val !== s.hue) applyItem(PAGE.color, ITEM.hue, val, { key: "hue" });
                    }}
                    onKeyUp={(e) => {
                      const val = Number(e.currentTarget.value);
                      if (val !== s.hue) applyItem(PAGE.color, ITEM.hue, val, { key: "hue" });
                    }}
                  />
                  <span className="slider-value tabular">{hue}</span>
                </div>

                <div className="slider-row">
                  <label htmlFor="ehw-saturation" className="slider-label">
                    饱和度
                  </label>
                  <input
                    id="ehw-saturation"
                    type="range"
                    min={0}
                    max={100}
                    value={saturation}
                    disabled={disabled}
                    className="range-input"
                    onPointerDown={() => {
                      draggingRef.current = true;
                    }}
                    onChange={(e) => setSaturation(Number(e.target.value))}
                    onPointerUp={(e) => {
                      draggingRef.current = false;
                      const val = Number(e.currentTarget.value);
                      if (val !== s.saturation)
                        applyItem(PAGE.color, ITEM.saturation, val, {
                          key: "saturation",
                        });
                    }}
                    onKeyUp={(e) => {
                      const val = Number(e.currentTarget.value);
                      if (val !== s.saturation)
                        applyItem(PAGE.color, ITEM.saturation, val, {
                          key: "saturation",
                        });
                    }}
                  />
                  <span className="slider-value tabular">{saturation}</span>
                </div>

                <div className="row wrap" style={{ gap: 6, marginTop: 2 }}>
                  <span className="badge tabular">R {s.red}</span>
                  <span className="badge tabular">G {s.green}</span>
                  <span className="badge tabular">B {s.blue}</span>
                  <span className="badge tabular">色彩模式 {s.colorMode}</span>
                </div>
              </div>
            </div>
          </div>

          {/* 画面增强 */}
          <div className="card">
            <div className="card-title">画面增强</div>
            <div className="stack" style={{ gap: 12 }}>
              <div className="setting-row" style={{ paddingTop: 0 }}>
                <div className="row" style={{ gap: 8 }}>
                  <Flame size={14} />
                  <span style={{ fontSize: 12.5 }}>DCR 动态对比度</span>
                </div>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.dcr === 1}
                    disabled={disabled}
                    onChange={(e) =>
                      applyItem(PAGE.main, ITEM.dcr, e.target.checked ? 1 : 0, {
                        key: "dcr",
                      })
                    }
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <div className="row" style={{ gap: 8 }}>
                  <Crosshair size={14} />
                  <span style={{ fontSize: 12.5 }}>准星</span>
                </div>
                <div className="segmented segmented-sm" role="radiogroup" aria-label="准星样式">
                  {SIGHT_LABELS.map((label, idx) => (
                    <button
                      key={idx}
                      type="button"
                      role="radio"
                      aria-checked={s.sight === idx}
                      disabled={disabled}
                      className={`segmented-btn ${s.sight === idx ? "active" : ""}`}
                      title={label}
                      onClick={() =>
                        applyItem(PAGE.main, ITEM.sight, idx, { key: "sight" })
                      }
                    >
                      {idx === 0 ? "关" : `${idx}`}
                    </button>
                  ))}
                </div>
              </div>

              <div className="setting-row">
                <div className="row" style={{ gap: 8 }}>
                  <Zap size={14} />
                  <span style={{ fontSize: 12.5 }}>UltraHDR</span>
                  <span className={`badge ${s.hdrStatus === 1 ? "badge-accent" : ""}`}>
                    {s.hdrStatus === 1 ? "生效中" : "未激活"}
                  </span>
                </div>
                <div className="row" style={{ gap: 8 }}>
                  <div
                    className="segmented segmented-sm"
                    role="radiogroup"
                    aria-label="HDR 模式"
                    title={`设备上报 hdrSwitch=${s.hdrSwitch}（0 开 / 1 关 / 2 自动），hdrStatus=${s.hdrStatus}（1 生效）`}
                  >
                    {[
                      { value: 1, label: "关" },
                      { value: 0, label: "开" },
                      { value: 2, label: "自动" },
                    ].map((opt) => (
                      <button
                        key={opt.value}
                        type="button"
                        role="radio"
                        aria-checked={s.hdrSwitch === opt.value}
                        disabled={disabled}
                        className={`segmented-btn ${s.hdrSwitch === opt.value ? "active" : ""}`}
                        onClick={() => {
                          if (opt.value === s.hdrSwitch) return;
                          applyItem(PAGE.hdr, ITEM.hdrSwitch, opt.value, {
                            key: "hdr",
                            toast: "已切换 UltraHDR 模式",
                          });
                        }}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="setting-row">
                <div className="row" style={{ gap: 8 }}>
                  <span style={{ fontSize: 12.5 }}>FreeSync</span>
                </div>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.freeSync === 1}
                    disabled={disabled}
                    onChange={(e) =>
                      applyItem(PAGE.aspect, ITEM.freeSync, e.target.checked ? 1 : 0, {
                        key: "freesync",
                      })
                    }
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <div className="row" style={{ gap: 8 }}>
                  <span style={{ fontSize: 12.5 }}>显示比例</span>
                  <span
                    className="info-tip"
                    title="协议中为枚举值 1–4（文档已验证 1/2/4，3 未验证）；具体名称取决于机型，切换时屏幕会短暂黑屏"
                  >
                    <Info size={12} />
                  </span>
                </div>
                <select
                  className="select tabular"
                  style={{ minWidth: 120 }}
                  value={s.aspectRatio}
                  disabled={disabled}
                  onChange={(e) =>
                    applyItem(PAGE.aspect, ITEM.aspectRatio, Number(e.target.value), {
                      key: "aspect",
                      toast: "已切换显示比例；设备可能短暂重连",
                    })
                  }
                >
                  {(s.aspectRatio < 1 || s.aspectRatio > 4
                    ? [1, 2, 3, 4, s.aspectRatio]
                    : [1, 2, 3, 4]
                  ).map((v) => (
                    <option key={v} value={v}>
                      比例 {v}
                    </option>
                  ))}
                </select>
              </div>

              <div className="setting-row" style={{ borderBottom: "none", paddingBottom: 0 }}>
                <div className="row" style={{ gap: 8 }}>
                  <span style={{ fontSize: 12.5 }}>画面模式</span>
                  <span
                    className="info-tip"
                    title="协议中的画面模式枚举值（文档实测 1、2 往返），具体名称见机身 OSD"
                  >
                    <Info size={12} />
                  </span>
                </div>
                <select
                  className="select tabular"
                  style={{ minWidth: 120 }}
                  value={s.displayMode}
                  disabled={disabled}
                  onChange={(e) =>
                    applyItem(PAGE.main, ITEM.displayMode, Number(e.target.value), {
                      key: "display-mode",
                    })
                  }
                >
                  {(s.displayMode < 1 || s.displayMode > 6
                    ? [1, 2, 3, 4, 5, 6, s.displayMode]
                    : [1, 2, 3, 4, 5, 6]
                  ).map((v) => (
                    <option key={v} value={v}>
                      模式 {v}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </div>

          {/* 实验性功能 */}
          <details className="card" style={{ padding: 0 }}>
            <summary
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "12px 16px",
                cursor: "pointer",
                fontSize: 12.5,
                fontWeight: 600,
                listStyle: "none",
              }}
            >
              <ChevronDown size={14} />
              <span>实验性功能（未逐一验证）</span>
            </summary>
            <div className="stack" style={{ gap: 10, padding: "0 16px 14px" }}>
              <div className="setting-row" style={{ paddingTop: 0 }}>
                <span style={{ fontSize: 12.5 }}>180° 旋转</span>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.rotation180 === 1}
                    disabled={disabled}
                    onChange={(e) => {
                      const target = e.target.checked ? 1 : 0;
                      applyItem(PAGE.main, ITEM.rotation180, target, {
                        key: "rotation",
                        confirmText: "180° 旋转项尚未在本固件上验证，切换将改变面板显示方向，是否继续？",
                      });
                    }}
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <span style={{ fontSize: 12.5 }}>输入端口</span>
                <select
                  className="select tabular"
                  style={{ minWidth: 120 }}
                  value={s.port}
                  disabled={disabled}
                  onChange={(e) => {
                    const target = Number(e.target.value);
                    applyItem(PAGE.main, ITEM.port, target, {
                      key: "port",
                      confirmText:
                        "切换输入端口会把面板切到另一路信号（0=USB-C，1=HDMI），可能造成当前画面丢失，是否继续？",
                    });
                  }}
                >
                  <option value={0}>USB-C</option>
                  <option value={1}>HDMI</option>
                </select>
              </div>

              <div className="setting-row">
                <span style={{ fontSize: 12.5 }}>键盘 / 自动端口</span>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.autoPort === 1}
                    disabled={disabled}
                    onChange={(e) => {
                      const target = e.target.checked ? 1 : 0;
                      applyItem(PAGE.main, ITEM.autoPort, target, {
                        key: "autoport",
                        confirmText: "键盘/自动端口项尚未在本固件上验证，是否继续写入？",
                      });
                    }}
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <span style={{ fontSize: 12.5 }}>音乐模式</span>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.music === 1}
                    disabled={disabled}
                    onChange={(e) => {
                      const target = e.target.checked ? 1 : 0;
                      applyItem(PAGE.hdr, ITEM.music, target, {
                        key: "music",
                        confirmText: "音乐模式尚未在本固件上逐一验证，是否继续写入？",
                      });
                    }}
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <span style={{ fontSize: 12.5 }}>护眼模式</span>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.eyeshield === 1}
                    disabled={disabled}
                    onChange={(e) => {
                      const target = e.target.checked ? 1 : 0;
                      applyItem(PAGE.hdr, ITEM.eyeshield, target, {
                        key: "eyeshield",
                        confirmText: "护眼模式尚未在本固件上逐一验证，是否继续写入？",
                      });
                    }}
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="setting-row">
                <span style={{ fontSize: 12.5 }}>文本模式</span>
                <label className="switch">
                  <input
                    type="checkbox"
                    checked={s.text === 1}
                    disabled={disabled}
                    onChange={(e) => {
                      const target = e.target.checked ? 1 : 0;
                      applyItem(PAGE.hdr, ITEM.text, target, {
                        key: "text",
                        confirmText: "文本模式尚未在本固件上逐一验证，是否继续写入？",
                      });
                    }}
                  />
                  <span className="switch-track" />
                </label>
              </div>

              <div className="row-between" style={{ paddingTop: 4 }}>
                <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                  恢复显示器默认设置
                </span>
                <button
                  type="button"
                  className="btn btn-sm btn-danger"
                  disabled={disabled}
                  onClick={() =>
                    applyItem(PAGE.main, ITEM.reset, 1, {
                      key: "reset",
                      confirmText:
                        "恢复默认会重置面板上的亮度、对比度、色彩与增强设置，且可能造成短暂黑屏。确定恢复？",
                      toast: "已发送恢复默认命令",
                    })
                  }
                >
                  <RotateCcw size={12} />
                  <span>恢复默认</span>
                </button>
              </div>
            </div>
          </details>
        </>
      )}
    </div>
  );
};
