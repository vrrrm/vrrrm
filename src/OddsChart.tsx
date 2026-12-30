import { useState } from "react";
import type { OddsHistory } from "./api";
import { arrowKey, CarMark, clamp, pointerAt, useWidth } from "./chart";
import { Car } from "./components";
import { oddsLabel, timeLabel } from "./format";
import { linePath, pickLabels, spread } from "./plot";

const H = 320;
const LEFT = 44;
const TOP = 16;
const BOTTOM = 36;
/** 右端の車番を置く幅 */
const RIGHT = 56;
/** 締切後の1点は、時間の目盛りから外して右に離す */
const CLOSED = 72;
const TICKS = [1, 2, 3, 5, 10, 20, 30, 50, 100, 200, 300, 500, 1000, 2000, 5000, 10000];

/** 単勝オッズの推移。何十倍も離れるので、縦は対数の目盛り */
export default function OddsChart({ history: { points, cars } }: { history: OddsHistory }) {
  const [active, setActive] = useState<{ at: number; car: number | null } | null>(null);
  const [plot, W] = useWidth();
  const values = cars.flatMap((c) => c.win.filter((v) => v !== null));
  if (points.length < 2 || values.length === 0) {
    if (points.length === 0) return null;
    return (
      <p className="muted">
        {points[0]!.closed
          ? "締切前のオッズを取っていないので、推移は出せません。"
          : "締切までにもう一度オッズを取り直すと、ここに推移が出ます。"}
      </p>
    );
  }

  const last = points.length - 1;
  const closed = points[last]!.closed;
  const right = W - RIGHT;
  const open = closed ? points.slice(0, -1) : points;
  const span = open.at(-1)!.elapsedS;
  const openRight = closed ? right - CLOSED : right;
  const x = (i: number) => {
    if (points[i]!.closed) return right;
    return span === 0 ? openRight : LEFT + 12 + (points[i]!.elapsedS / span) * (openRight - LEFT - 12);
  };
  const low = Math.log(Math.max(1, Math.min(...values) * 0.9));
  const high = Math.log(Math.max(...values) * 1.1);
  const y = (odds: number) => H - BOTTOM - ((Math.log(odds) - low) / (high - low)) * (H - BOTTOM - TOP);
  const ticks = TICKS.filter((t) => Math.log(t) >= low && Math.log(t) <= high);

  /** その時点のオッズを、人気順に。票のない車と欠車は後ろ */
  const at = (i: number) =>
    cars
      .map((c) => ({ carNo: c.carNo, win: c.win[i] ?? null }))
      .sort((a, b) => (a.win ?? Infinity) - (b.win ?? Infinity));
  const favorite = at(last)[0]!.carNo;
  const strong = active?.car ?? favorite;
  const ordered = cars.toSorted((a, b) => Number(a.carNo === strong) - Number(b.carNo === strong));

  // 線の終わりに車番を付ける。右端で重なるものは上下に離し、線で結ぶ
  const ends = cars.flatMap((c) => {
    const end = c.win.findLastIndex((v) => v !== null);
    return end < 0 ? [] : [{ carNo: c.carNo, end, y: y(c.win[end]!) }];
  });
  const atRight = ends.filter((e) => e.end === last).sort((a, b) => a.y - b.y);
  const placed = spread(
    atRight.map((e) => e.y),
    20,
    H - BOTTOM + 6,
  );
  const labels = pickLabels(
    open.map((_, i) => x(i)),
    80,
  );

  return (
    <figure className="chart">
      <figcaption>単勝オッズの推移</figcaption>
      {/* 説明をグラフに重ねると線が隠れるので、上の決まった行に出す */}
      <p className="muted readout" role="status">
        {active ? (
          <>
            {timeLabel(points[active.at]!.at)}
            {points[active.at]!.closed && " (締切後)"}
            {at(active.at).map((c) => (
              <span key={c.carNo} className={c.carNo === strong ? "current" : undefined}>
                <Car no={c.carNo} /> {c.win === null ? "-" : oddsLabel(c.win)}
              </span>
            ))}
          </>
        ) : (
          `${points.length} 時点分です。下ほど人気で、太い線は ${favorite} 号車(最後の1番人気)です。`
        )}
      </p>
      <div className="plot" ref={plot}>
        <svg
          viewBox={`0 0 ${W} ${H}`}
          role="img"
          aria-label="単勝オッズの推移。左右の矢印キーで時刻、上下で車を移れます"
          tabIndex={0}
          onPointerMove={(e) => {
            const p = pointerAt(e, W);
            const near = points.map((_, i) => i).reduce((a, b) => (Math.abs(x(b) - p.x) < Math.abs(x(a) - p.x) ? b : a));
            const marks = at(near).flatMap((c) => (c.win === null ? [] : [{ carNo: c.carNo, y: y(c.win) }]));
            // 右端では、離して置いた車番のほうに合わせる
            const targets = p.x > right + 8 ? atRight.map((c, i) => ({ carNo: c.carNo, y: placed[i]! })) : marks;
            const car = targets.reduce<{ carNo: number; y: number } | null>(
              (a, b) => (a && Math.abs(a.y - p.y) <= Math.abs(b.y - p.y) ? a : b),
              null,
            );
            setActive({ at: near, car: car?.carNo ?? null });
          }}
          onPointerLeave={() => setActive(null)}
          onFocus={() => setActive((a) => a ?? { at: last, car: favorite })}
          onBlur={() => setActive(null)}
          onKeyDown={(e) => {
            const by = arrowKey(e);
            if (!by) return;
            const i = clamp((active?.at ?? last) + by.dx, last);
            // 上がオッズの高い側
            const list = at(i).filter((c) => c.win !== null);
            const now = list.findIndex((c) => c.carNo === strong);
            const next = list[clamp(Math.max(0, now) - by.dy, Math.max(0, list.length - 1))];
            setActive({ at: i, car: by.dy ? (next?.carNo ?? strong) : strong });
          }}
        >
          {ticks.map((t) => (
            <g key={t}>
              <line className="grid" x1={LEFT} x2={right} y1={y(t)} y2={y(t)} />
              <text x={LEFT - 8} y={y(t) + 4} textAnchor="end">
                {t.toLocaleString()}
              </text>
            </g>
          ))}
          {active && <line className="cross" x1={x(active.at)} x2={x(active.at)} y1={TOP - 8} y2={H - BOTTOM + 4} />}
          {ordered.map((c) => (
            <g key={c.carNo} className={c.carNo === strong ? undefined : "quiet"}>
              <path
                className="line"
                d={linePath(c.win.map((v, i) => (v === null ? null : [x(i), y(v)])))}
              />
              {c.win.map((v, i) => v !== null && <circle key={i} cx={x(i)} cy={y(v)} r={c.carNo === strong ? 5 : 4} />)}
            </g>
          ))}
          {atRight.map((e, i) => (
            <g key={e.carNo}>
              <line className="lead" x1={right + 6} x2={right + 24} y1={e.y} y2={placed[i]} />
              <CarMark no={e.carNo} x={right + 36} y={placed[i]!} strong={e.carNo === strong} />
            </g>
          ))}
          {/* 途中で票がなくなった車(欠車など)は、線の切れた所に付ける */}
          {ends
            .filter((e) => e.end < last)
            .map((e) => (
              <CarMark key={e.carNo} no={e.carNo} x={x(e.end) + 18} y={e.y} strong={e.carNo === strong} />
            ))}
          {labels.map((i) => (
            <text key={i} x={x(i)} y={H - 10} textAnchor="middle">
              {timeLabel(points[i]!.at)}
            </text>
          ))}
          {closed && (
            <text x={right} y={H - 10} textAnchor="middle">
              締切後
            </text>
          )}
        </svg>
      </div>
      <details>
        <summary>表で見る</summary>
        <div className="scroll">
          <table className="history-odds">
            <thead>
              <tr>
                <th>時刻</th>
                {cars.map((c) => (
                  <th key={c.carNo} className="num">
                    <Car no={c.carNo} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {points.map((p, i) => (
                <tr key={p.at}>
                  <td>
                    {timeLabel(p.at)}
                    {p.closed && " 締切後"}
                  </td>
                  {cars.map((c) => (
                    <td key={c.carNo} className="num">
                      {c.win[i] == null ? "-" : oddsLabel(c.win[i])}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </figure>
  );
}
