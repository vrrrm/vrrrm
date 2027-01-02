import { useState } from "react";
import type { LapLine, ResultView } from "./api";
import { arrowKey, CarMark, clamp, pointerAt, useWidth } from "./chart";
import { Car } from "./components";
import { lapLabel, personName } from "./format";
import { linePath } from "./plot";

const LEFT = 44;
const RIGHT = 20;
const TOP = 18;
const STEP = 28;

interface Props {
  laps: LapLine[];
  results: ResultView[];
}

/** 周回ごとの順位。車番をそのまま点にするので、色が見分けられなくても追える */
export default function LapChart({ laps, results }: Props) {
  const [active, setActive] = useState<{ lap: number; rank: number } | null>(null);
  const [plot, W] = useWidth();
  const count = laps[0]?.ranks.length ?? 0;
  if (count < 2) return null;

  const last = count - 1;
  const deepest = Math.max(...laps.flatMap((l) => l.ranks.map((r) => r ?? 0)));
  const x = (lap: number) => LEFT + 16 + (lap * (W - LEFT - RIGHT - 32)) / last;
  const y = (rank: number) => TOP + (rank - 1) * STEP;
  const height = y(deepest) + 40;
  const name = (carNo: number) => {
    const found = results.find((r) => r.carNo === carNo);
    return found ? personName(found.playerName) : "";
  };

  const pointed = active && laps.find((l) => l.ranks[active.lap] === active.rank);
  const winner = results.find((r) => r.finishOrder === 1)?.carNo ?? laps[0]!.carNo;
  const strong = pointed?.carNo ?? winner;
  const move = (lap: number, rank: number) =>
    setActive({ lap: clamp(lap, last), rank: 1 + clamp(rank - 1, deepest - 1) });
  /** ゴールはしたのに、失格などで着がない車。図の順位と着がずれる */
  const goal = (carNo: number) => laps.find((l) => l.carNo === carNo)?.ranks[last];
  const placeless = results.filter((r) => r.finishOrder === null && r.accidentName && goal(r.carNo));
  // 太い線とその車番を、ほかの車より手前に描く
  const ordered = laps.toSorted((a, b) => Number(a.carNo === strong) - Number(b.carNo === strong));

  return (
    <figure className="chart">
      <figcaption>周回ごとの順位</figcaption>
      {/* 説明をグラフに重ねると先の周が隠れるので、上の決まった行に出す */}
      <p className="muted" role="status">
        {active && pointed ? (
          <>
            <Car no={pointed.carNo} /> {name(pointed.carNo)}: {lapLabel(active.lap, count)} {active.rank}位
          </>
        ) : (
          `太い線は ${winner} 号車(1着)です。ほかの車は、車番を指すと追えます。`
        )}
      </p>
      <div className="plot" ref={plot}>
        <svg
          viewBox={`0 0 ${W} ${height}`}
          height={height}
          role="img"
          aria-label="周回ごとの順位。左右の矢印キーで周回、上下で順位を移れます"
          tabIndex={0}
          onPointerMove={(e) => {
            const at = pointerAt(e, W);
            move(Math.round(((at.x - x(0)) / (x(last) - x(0))) * last), 1 + Math.round((at.y - TOP) / STEP));
          }}
          onPointerLeave={() => setActive(null)}
          onFocus={() => setActive((a) => a ?? { lap: last, rank: 1 })}
          onBlur={() => setActive(null)}
          onKeyDown={(e) => {
            const by = arrowKey(e);
            if (by) move((active?.lap ?? last) + by.dx, (active?.rank ?? 1) + by.dy);
          }}
        >
          {Array.from({ length: deepest }, (_, i) => (
            <g key={i}>
              <line className="grid" x1={LEFT} x2={W - RIGHT} y1={y(i + 1)} y2={y(i + 1)} />
              <text x={LEFT - 8} y={y(i + 1) + 4} textAnchor="end">
                {i + 1}位
              </text>
            </g>
          ))}
          {ordered.map((l) => (
            <path
              key={l.carNo}
              className={l.carNo === strong ? "line" : "line quiet"}
              d={linePath(l.ranks.map((rank, lap) => (rank === null ? null : [x(lap), y(rank)])))}
            />
          ))}
          {ordered.flatMap((l) =>
            l.ranks.map(
              (rank, lap) =>
                rank !== null && (
                  <CarMark key={`${l.carNo}/${lap}`} no={l.carNo} x={x(lap)} y={y(rank)} strong={l.carNo === strong} />
                ),
            ),
          )}
          {Array.from({ length: count }, (_, lap) => (
            <text key={lap} x={x(lap)} y={height - 8} textAnchor="middle">
              {lapLabel(lap, count)}
            </text>
          ))}
        </svg>
      </div>
      {placeless.map((r) => (
        <p key={r.carNo} className="muted">
          {r.carNo} 号車は {goal(r.carNo)}位でゴールしましたが、着はありません({r.accidentName})。
        </p>
      ))}
      <details>
        <summary>表で見る</summary>
        <table className="laps">
          <thead>
            <tr>
              <th>車</th>
              <th>選手</th>
              {Array.from({ length: count }, (_, lap) => (
                <th key={lap} className="num">
                  {lapLabel(lap, count)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {laps.map((l) => (
              <tr key={l.carNo}>
                <td>
                  <Car no={l.carNo} />
                </td>
                <td>{name(l.carNo)}</td>
                {l.ranks.map((rank, lap) => (
                  <td key={lap} className="num">
                    {rank ?? "-"}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </figure>
  );
}
