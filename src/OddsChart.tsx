import { useState } from "react";
import type { OddsHistory } from "./api";
import { arrowKey, CarMark, clamp, ComboMark, comboWidth, pointerAt, useWidth } from "./chart";
import { Car } from "./components";
import { betName, comboLabel, comboMark, oddsRange, timeLabel } from "./format";
import { linePath, pickLabels, spread } from "./plot";

const H = 320;
const LEFT = 44;
const TOP = 16;
const BOTTOM = 36;
/** 締切後の1点は、時間の目盛りから外して右に離す */
const CLOSED = 72;
const TICKS = [1, 2, 3, 5, 10, 20, 30, 50, 100, 200, 300, 500, 1000, 2000, 5000, 10000, 20000, 50000];

export const comboKey = (cars: readonly number[]) => cars.join("-");

interface Props {
  bet: string;
  history: OddsHistory;
  /** 線を引く買い目。人気の高い順 */
  shown: readonly string[];
  /** 最後の1番人気 */
  top: string | undefined;
}

/** オッズの推移。何十倍も離れるので、縦は対数の目盛り。幅のあるオッズは、低いほうで線を引く */
export default function OddsChart({ bet, history: { points, lines: all }, shown, top }: Props) {
  const [active, setActive] = useState<{ at: number; key: string | null } | null>(null);
  const [plot, W] = useWidth();
  const lines = all.flatMap((l) => (shown.includes(comboKey(l.cars)) ? [{ ...l, key: comboKey(l.cars) }] : []));
  const single = lines.every((l) => l.cars.length === 1);
  const values = lines.flatMap((l) => l.low.filter((v) => v !== null));
  if (points.length < 2 || values.length === 0) {
    if (points.length === 0) return null;
    return (
      <p className="muted">
        {points.length >= 2
          ? "上のオッズの表で、票のある買い目を選ぶと、ここに推移が出ます。"
          : points[0]!.closed
            ? "締切前のオッズを取っていないので、推移は出せません。"
            : "締切までにもう一度オッズを取り直すと、ここに推移が出ます。"}
      </p>
    );
  }

  /** 右端の札を置く幅 */
  const mark = single ? 20 : Math.max(...lines.map((l) => comboWidth(comboMark(bet, l.cars))));
  const last = points.length - 1;
  const closed = points[last]!.closed;
  const right = W - 36 - mark;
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

  /** その時点のオッズを、人気順に。票のない買い目と欠車は後ろ */
  const at = (i: number) =>
    lines
      .map((l) => ({ key: l.key, cars: l.cars, low: l.low[i] ?? null, high: l.high[i] ?? null }))
      .sort((a, b) => (a.low ?? Infinity) - (b.low ?? Infinity));
  const favorite = at(last)[0]!;
  const strong = lines.some((l) => l.key === active?.key) ? active!.key : favorite.key;
  const ordered = lines.toSorted((a, b) => Number(a.key === strong) - Number(b.key === strong));

  // 線の終わりに札を付ける。右端で重なるものは上下に離し、線で結ぶ
  const ends = lines.flatMap((l) => {
    const end = l.low.findLastIndex((v) => v !== null);
    return end < 0 ? [] : [{ key: l.key, cars: l.cars, end, y: y(l.low[end]!) }];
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
  /** 左端が `x` の札 */
  const tag = (l: { key: string; cars: number[] }, x: number, y: number) =>
    single ? (
      <CarMark no={l.cars[0]!} x={x + 10} y={y} strong={l.key === strong} />
    ) : (
      <ComboMark text={comboMark(bet, l.cars)} x={x} y={y} strong={l.key === strong} />
    );
  const title = `${betName(bet)}オッズの推移`;
  const ranged = lines.some((l) => l.high.some((v, i) => v !== l.low[i]));
  const best = single ? `${favorite.key} 号車` : comboLabel(bet, favorite.cars);

  return (
    <figure className="chart">
      <figcaption>{title}</figcaption>
      {lines.length < all.length && (
        <p className="muted">
          {all.length} 通りのうち、{lines.length} 通りを出しています。上のオッズの表で選べます。
        </p>
      )}
      {/* 説明をグラフに重ねると線が隠れるので、上の決まった行に出す */}
      <p className={bet === "tns" ? "muted readout" : "muted readout tall"} role="status">
        {active ? (
          <>
            {timeLabel(points[active.at]!.at)}
            {points[active.at]!.closed && " (締切後)"}
            {at(active.at).map((l) => (
              <span key={l.key} className={l.key === strong ? "current" : undefined}>
                {single ? <Car no={l.cars[0]!} /> : <span className="combo">{comboMark(bet, l.cars)}</span>}{" "}
                {l.low === null ? "-" : oddsRange(l.low, l.high)}
              </span>
            ))}
          </>
        ) : (
          `${points.length} 時点分です。下ほど人気で、太い線は ${best}(${
            favorite.key === top ? "最後の1番人気" : "選んだ中で、最後にいちばん人気"
          })です。${ranged ? "線は、幅のあるオッズの低いほうです。" : ""}`
        )}
      </p>
      <div className="plot" ref={plot}>
        <svg
          viewBox={`0 0 ${W} ${H}`}
          height={H}
          role="img"
          aria-label={`${title}。左右の矢印キーで時刻、上下で${single ? "車" : "買い目"}を移れます`}
          tabIndex={0}
          onPointerMove={(e) => {
            const p = pointerAt(e, W);
            const near = points.map((_, i) => i).reduce((a, b) => (Math.abs(x(b) - p.x) < Math.abs(x(a) - p.x) ? b : a));
            const marks = at(near).flatMap((l) => (l.low === null ? [] : [{ key: l.key, y: y(l.low) }]));
            // 右端では、離して置いた札のほうに合わせる
            const targets = p.x > right + 8 ? atRight.map((l, i) => ({ key: l.key, y: placed[i]! })) : marks;
            const line = targets.reduce<{ key: string; y: number } | null>(
              (a, b) => (a && Math.abs(a.y - p.y) <= Math.abs(b.y - p.y) ? a : b),
              null,
            );
            setActive({ at: near, key: line?.key ?? null });
          }}
          onPointerLeave={() => setActive(null)}
          onFocus={() => setActive((a) => a ?? { at: last, key: favorite.key })}
          onBlur={() => setActive(null)}
          onKeyDown={(e) => {
            const by = arrowKey(e);
            if (!by) return;
            const i = clamp((active?.at ?? last) + by.dx, last);
            // 上がオッズの高い側
            const list = at(i).filter((l) => l.low !== null);
            const now = list.findIndex((l) => l.key === strong);
            const next = list[clamp(Math.max(0, now) - by.dy, Math.max(0, list.length - 1))];
            setActive({ at: i, key: by.dy ? (next?.key ?? strong) : strong });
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
          {ordered.map((l) => (
            <g key={l.key} className={l.key === strong ? undefined : "quiet"}>
              <path className="line" d={linePath(l.low.map((v, i) => (v === null ? null : [x(i), y(v)])))} />
              {l.low.map((v, i) => v !== null && <circle key={i} cx={x(i)} cy={y(v)} r={l.key === strong ? 5 : 4} />)}
            </g>
          ))}
          {atRight.map((e, i) => (
            <g key={e.key}>
              <line className="lead" x1={right + 6} x2={right + 24} y1={e.y} y2={placed[i]} />
              {tag(e, right + 26, placed[i]!)}
            </g>
          ))}
          {/* 途中で票がなくなった買い目(欠車など)は、線の切れた所に付ける */}
          {ends
            .filter((e) => e.end < last)
            .map((e) => (
              <g key={e.key}>{tag(e, x(e.end) + 8, e.y)}</g>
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
        <div className="scroll wide">
          <table className="history-odds">
            <thead>
              <tr>
                <th>時刻</th>
                {lines.map((l) => (
                  <th key={l.key} className="num">
                    {single ? <Car no={l.cars[0]!} /> : comboLabel(bet, l.cars)}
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
                  {lines.map((l) => (
                    <td key={l.key} className="num">
                      {l.low[i] == null ? "-" : oddsRange(l.low[i], l.high[i] ?? null)}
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
