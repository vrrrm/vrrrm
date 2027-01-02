import { useState } from "react";
import type { HistoryRow } from "./api";
import { arrowKey, clamp, pointerAt, useWidth } from "./chart";
import { dayLabel, finishLabel, placeName, seconds, trackLabel } from "./format";
import { linePath, niceTicks } from "./plot";

const LEFT = 46;
const RIGHT = 44;
const TOP = 12;
const STEP = 18;
/** 8着の段。タイムも、上からここまでの高さに収める */
const FLOOR = TOP + 7 * STEP;
/** 値を置けない走の段 */
const NONE = FLOOR + STEP;
const ORDERS = [1, 3, 5, 8];

interface Time {
  label: string;
  digits: 2 | 3;
  read: (r: HistoryRow) => number | null;
  /** 走路状態で大きく変わるので、同じ走路の走だけを比べる */
  sameTrack: boolean;
}

const TIMES = {
  trial: { label: "試走タイム", digits: 2, read: (r) => r.trialMs, sameTrack: true },
  race: { label: "競走タイム", digits: 3, read: (r) => r.raceMs, sameTrack: true },
  st: { label: "ST", digits: 2, read: (r) => r.stMs, sameTrack: false },
} satisfies Record<string, Time>;

export type RunValue = "order" | keyof typeof TIMES;

const TABS: [RunValue, string][] = [
  ["order", "着順"],
  ["trial", TIMES.trial.label],
  ["race", TIMES.race.label],
  ["st", TIMES.st.label],
];

interface Props {
  rows: HistoryRow[];
  /** 何の推移を出すか */
  value: RunValue;
  onValue: (value: RunValue) => void;
  /** タイムを比べる走路状態 */
  track: number;
}

/** 着順やタイムの推移。左が古い。値は下の戦績の表にもある */
export default function RunChart({ rows, value, onValue, track }: Props) {
  const [active, setActive] = useState<number | null>(null);
  const [plot, W] = useWidth();
  const runs = rows.toReversed();
  if (runs.length < 2) return null;

  const time: Time | null = value === "order" ? null : TIMES[value];
  const values = runs.map((r) => {
    if (!time) return r.finishOrder;
    return r.counted && (!time.sameTrack || r.situation === track) ? time.read(r) : null;
  });
  const placed = values.filter((v) => v !== null);
  const ticks = !time ? ORDERS : placed.length > 0 ? niceTicks(placed) : [];
  const [low, high] = [ticks[0] ?? 0, ticks.at(-1) ?? 1];
  const text = (v: number, digits = time?.digits) => (digits ? seconds(v, digits) : `${v}着`);

  const x = (i: number) => LEFT + (i * (W - LEFT - RIGHT)) / (runs.length - 1);
  const y = (v: number | null) => (v === null ? NONE : TOP + ((v - low) / (high - low)) * (FLOOR - TOP));
  const points = values.map((v, i) => (v === null ? null : ([x(i), y(v)] as const)));
  // 値のない走では線を切る。同じ走路だけを比べるときは、ほかの走路の走をまたいでつなぐ
  const line = linePath(time?.sameTrack ? points.filter((p) => p !== null) : points);
  const none = values.includes(null);
  const bottom = none ? NONE : FLOOR;
  const height = bottom + 32;
  const last = runs.length - 1;
  const point = active === null ? undefined : runs[active];
  const title = `${time?.label ?? "着順"}の推移`;
  const on = trackLabel(track) || "この条件の";

  return (
    <figure className="chart">
      <figcaption>
        {title}(直近 {runs.length} 走、左が古い)
      </figcaption>
      <div className="chips">
        {TABS.map(([id, label]) => (
          <button key={id} type="button" aria-current={id === value || undefined} onClick={() => onValue(id)}>
            {label}
          </button>
        ))}
      </div>
      <div className="plot" ref={plot}>
        <svg
          viewBox={`0 0 ${W} ${height}`}
          height={height}
          role="img"
          aria-label={`直近 ${runs.length} 走の${title}。左右の矢印キーで1走ずつ読めます`}
          tabIndex={0}
          onPointerMove={(e) =>
            setActive(clamp(Math.round(((pointerAt(e, W).x - LEFT) / (W - LEFT - RIGHT)) * last), last))
          }
          onPointerLeave={() => setActive(null)}
          onFocus={() => setActive((i) => i ?? last)}
          onBlur={() => setActive(null)}
          onKeyDown={(e) => {
            const by = arrowKey(e);
            if (by) setActive((i) => clamp((i ?? last) + by.dx, last));
          }}
        >
          {ticks.map((tick) => (
            <g key={tick}>
              <line className="grid" x1={LEFT} x2={W - RIGHT} y1={y(tick)} y2={y(tick)} />
              <text x={LEFT - 12} y={y(tick) + 4} textAnchor="end">
                {text(tick, time ? 2 : undefined)}
              </text>
            </g>
          ))}
          {none && (
            <text x={LEFT - 12} y={NONE + 4} textAnchor="end">
              {time?.sameTrack ? "ほか" : "なし"}
            </text>
          )}
          {active !== null && <line className="cross" x1={x(active)} x2={x(active)} y1={TOP - 6} y2={bottom + 6} />}
          <path d={line} className="line" />
          {runs.map((r, i) => {
            const v = values[i]!;
            return v === null ? (
              <text key={i} x={x(i)} y={NONE + 4} textAnchor="middle" className="miss">
                {(time?.sameTrack && r.counted && r.situation !== track && trackLabel(r.situation)) || "×"}
              </text>
            ) : (
              <circle key={i} cx={x(i)} cy={y(v)} r={i === active ? 6 : 4} />
            );
          })}
          <text x={x(last) + 10} y={y(values[last]!) + 4}>
            {values[last] !== null && text(values[last]!)}
          </text>
          <text x={LEFT} y={height - 6}>
            {dayLabel(runs[0]!.date, true)}
          </text>
          <text x={W - RIGHT} y={height - 6} textAnchor="end">
            {dayLabel(runs[last]!.date, true)}
          </text>
        </svg>
        {point && active !== null && (
          <div
            className="tooltip"
            role="status"
            style={{ left: `${(x(active) / W) * 100}%`, translate: active > last / 2 ? "calc(-100% - 12px)" : "12px" }}
          >
            <Reading run={point} time={time} />
          </div>
        )}
      </div>
      {time && (
        <p className="muted">
          上ほど{time.sameTrack ? "速い" : "早い"}値です。
          {time.sameTrack &&
            `走路状態で大きく変わるので、線でつなぐのは「${on}」の走だけです。ほかの走路の走は、下に走路状態だけを出します。`}
        </p>
      )}
    </figure>
  );
}

/** 指している走の中身。グラフに置けない走でも、値があれば出す */
function Reading({ run: r, time }: { run: HistoryRow; time: Time | null }) {
  const order = r.finishOrder !== null ? `${r.finishOrder}着` : finishLabel(r);
  return (
    <>
      <strong>{time ? seconds(time.read(r), time.digits) || "記録なし" : order}</strong>
      {time && ` ${[trackLabel(r.situation), order].filter(Boolean).join(" ")}`}
      <br />
      {dayLabel(r.date, true)} {placeName(r.place)} {r.raceNo}R
    </>
  );
}
