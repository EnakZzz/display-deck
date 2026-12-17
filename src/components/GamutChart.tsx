import React from "react";
import { ColorGamutInfo } from "../types";

interface GamutChartProps {
  gamut: ColorGamutInfo;
}

const SRGB: [number, number][] = [
  [0.64, 0.33],
  [0.3, 0.6],
  [0.15, 0.06],
];
const DCI_P3: [number, number][] = [
  [0.68, 0.32],
  [0.265, 0.69],
  [0.15, 0.06],
];

// Simplified CIE 1931 spectral locus boundary points
const LOCUS: [number, number][] = [
  [0.174, 0.005],
  [0.144, 0.03],
  [0.091, 0.133],
  [0.045, 0.295],
  [0.008, 0.538],
  [0.074, 0.834],
  [0.155, 0.806],
  [0.302, 0.692],
  [0.444, 0.555],
  [0.575, 0.424],
  [0.666, 0.334],
  [0.735, 0.265],
];

export const GamutChart: React.FC<GamutChartProps> = ({ gamut }) => {
  const toSvg = ([x, y]: [number, number]): string => {
    const sx = 14 + (x / 0.8) * 140;
    const sy = 152 - (y / 0.9) * 140;
    return `${sx.toFixed(1)},${sy.toFixed(1)}`;
  };

  const toXY = ([x, y]: [number, number]) => ({
    x: 14 + (x / 0.8) * 140,
    y: 152 - (y / 0.9) * 140,
  });

  const dispPts: [number, number][] = [gamut.redXy, gamut.greenXy, gamut.blueXy];
  const wp = toXY(gamut.whiteXy);

  const bars = [
    { label: "sRGB", value: gamut.srgbCoverage, color: "#38bdf8" },
    { label: "DCI-P3", value: gamut.dciP3Coverage, color: "#a78bfa" },
    { label: "Adobe RGB", value: gamut.adobeRgbCoverage, color: "#34d399" },
    { label: "Rec.2020", value: gamut.rec2020Coverage, color: "#fb923c" },
  ];

  return (
    <div className="gamut-layout">
      <svg
        viewBox="0 0 168 168"
        width="168"
        height="168"
        role="img"
        aria-label={`CIE 1931 色域图: sRGB ${gamut.srgbCoverage}%, DCI-P3 ${gamut.dciP3Coverage}%`}
        style={{ background: "#0b0f14", borderRadius: 8, border: "1px solid var(--border)" }}
      >
        {/* Subtle grid */}
        <line x1="14" y1="152" x2="154" y2="152" stroke="rgba(255,255,255,0.08)" strokeWidth="1" />
        <line x1="14" y1="12" x2="14" y2="152" stroke="rgba(255,255,255,0.08)" strokeWidth="1" />

        {/* Spectral horseshoe */}
        <polygon
          points={LOCUS.map(toSvg).join(" ")}
          fill="rgba(255,255,255,0.035)"
          stroke="rgba(255,255,255,0.16)"
          strokeWidth="1"
        />

        {/* DCI-P3 Reference */}
        <polygon
          points={DCI_P3.map(toSvg).join(" ")}
          fill="none"
          stroke="rgba(167,139,250,0.45)"
          strokeWidth="1"
          strokeDasharray="3 2"
        />

        {/* sRGB Reference */}
        <polygon
          points={SRGB.map(toSvg).join(" ")}
          fill="none"
          stroke="rgba(255,255,255,0.35)"
          strokeWidth="1"
          strokeDasharray="2 2"
        />

        {/* Display Native Gamut */}
        <polygon
          points={dispPts.map(toSvg).join(" ")}
          fill="rgba(56, 189, 248, 0.22)"
          stroke="#38bdf8"
          strokeWidth="1.6"
        />

        {/* Primaries & White Point */}
        <circle cx={toXY(gamut.redXy).x} cy={toXY(gamut.redXy).y} r="2.6" fill="#f87171" />
        <circle cx={toXY(gamut.greenXy).x} cy={toXY(gamut.greenXy).y} r="2.6" fill="#4ade80" />
        <circle cx={toXY(gamut.blueXy).x} cy={toXY(gamut.blueXy).y} r="2.6" fill="#60a5fa" />
        <circle cx={wp.x} cy={wp.y} r="2.2" fill="#ffffff" />

        <text x="18" y="24" fill="rgba(255,255,255,0.45)" fontSize="8.5">
          CIE 1931
        </text>
        <text x="108" y="24" fill="#a78bfa" fontSize="8">
          -- P3
        </text>
        <text x="132" y="24" fill="rgba(255,255,255,0.5)" fontSize="8">
          -- sRGB
        </text>
      </svg>

      <div className="gamut-bars">
        {bars.map((b) => (
          <div key={b.label} className="bar-row">
            <div className="bar-head">
              <span style={{ color: "var(--text-muted)" }}>{b.label}</span>
              <span className="tabular" style={{ fontWeight: 600 }}>
                {b.value.toFixed(1)}%
              </span>
            </div>
            <div className="bar-track">
              <div
                className="bar-fill"
                style={{ width: `${Math.min(100, Math.max(0, b.value))}%`, background: b.color }}
              />
            </div>
          </div>
        ))}
        <div className="row-between" style={{ paddingTop: 4, fontSize: 11.5, color: "var(--text-muted)" }}>
          <span>sRGB 色域容积</span>
          <span className="tabular" style={{ color: "var(--text)", fontWeight: 600 }}>
            {gamut.srgbVolume.toFixed(1)}% · {gamut.source}
          </span>
        </div>
      </div>
    </div>
  );
};
