import { useState } from "react";
import type { HistoryRow } from "./api";
import { arrowKey, clamp, pointerAt, useWidth } from "./chart";
import { dayLabel, finishLabel, placeName } from "./format";
import { linePath } from "./plot";

const LEFT = 40;
const RIGHT = 44;
const TOP = 12;
const STEP = 18;
/** 着のない走を置く段 */
const NONE = 9;

const y = (order: number | null) => TOP + ((order ?? NONE) - 1) * STEP;

/** 着順の推移。左が古い。値は下の戦績の表にもある */
export default function OrderChart({ rows }: { rows: HistoryRow[] }) {
  const [active, setActive] = useState<number | null>(null);
  const [plot, W] = useWidth();
  const runs = rows.toReversed();
  if (runs.length < 2) return null;

  const x = (i: number) => LEFT + (i * (W - LEFT - RIGHT)) / (runs.length - 1);
  // 着のない走では線を切る
  const line = linePath(runs.map((r, i) => (r.finishOrder === null ? null : [x(i), y(r.finishOrder)])));
  const none = runs.some((r) => r.finishOrder === null);
  const bottom = y(none ? NONE : 8);
  const height = bottom + 32;
  const last = runs.length - 1;
  const point = active === null ? undefined : runs[active];

  return (
    <figure className="chart">
      <figcaption>着順の推移(直近 {runs.length} 走、左が古い)</figcaption>
      <div className="plot" ref={plot}>
        <svg
          viewBox={`0 0 ${W} ${height}`}
          role="img"
          aria-label={`直近 ${runs.length} 走の着順の推移。左右の矢印キーで1走ずつ読めます`}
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
          {[1, 3, 5, 8].map((order) => (
            <g key={order}>
              <line className="grid" x1={LEFT} x2={W - RIGHT} y1={y(order)} y2={y(order)} />
              <text x={LEFT - 8} y={y(order) + 4} textAnchor="end">
                {order}着
              </text>
            </g>
          ))}
          {none && (
            <text x={LEFT - 8} y={y(null) + 4} textAnchor="end">
              なし
            </text>
          )}
          {active !== null && <line className="cross" x1={x(active)} x2={x(active)} y1={TOP - 6} y2={bottom + 6} />}
          <path d={line} className="line" />
          {runs.map((r, i) =>
            r.finishOrder === null ? (
              <text key={i} x={x(i)} y={y(null) + 4} textAnchor="middle" className="miss">
                ×
              </text>
            ) : (
              <circle key={i} cx={x(i)} cy={y(r.finishOrder)} r={i === active ? 6 : 4} />
            ),
          )}
          <text x={x(last) + 10} y={y(runs[last]!.finishOrder) + 4}>
            {runs[last]!.finishOrder !== null && `${runs[last]!.finishOrder}着`}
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
            <strong>
              {point.finishOrder !== null ? `${point.finishOrder}着` : finishLabel(null, point.accidentName)}
            </strong>
            <br />
            {dayLabel(point.date, true)} {placeName(point.place)} {point.raceNo}R
          </div>
        )}
      </div>
    </figure>
  );
}
