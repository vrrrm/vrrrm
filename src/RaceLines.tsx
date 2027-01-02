import type { RaceLine, RaceRef } from "./api";
import { Car, PlayerLink } from "./components";
import { betName, comboLabel, dayLabel, payoutLabel, placeName } from "./format";

interface Props {
  rows: RaceLine[];
  onOpen: (race: RaceRef) => void;
  /** いろいろな日のレースが並ぶか。日付と場を足し、払戻には賭式と買い目も出す */
  mixed?: boolean;
}

/** 1レースを1行で出す表。行を押すとレースを開く */
export default function RaceLines({ rows, onOpen, mixed = false }: Props) {
  return (
    <table className="lines">
      <thead>
        <tr>
          {mixed && <th>日付</th>}
          {mixed && <th>場</th>}
          <th>R</th>
          {!mixed && <th>発走</th>}
          <th>レース名</th>
          <th>1着</th>
          <th>2着</th>
          <th>3着</th>
          <th className="num" title="1着の車の、単勝の人気">
            単勝人気
          </th>
          <th className="num">{mixed ? "払戻" : "3連単"}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => {
          const open = () => onOpen({ place: r.place, date: r.date, raceNo: r.raceNo });
          return (
            <tr
              key={`${r.place}/${r.date}/${r.raceNo}`}
              onClick={(e) => {
                // 選手の名前を押したときと、文字を選んでいるときは、開かない
                const onButton = e.target instanceof Element && e.target.closest("button");
                if (!onButton && !window.getSelection()?.toString()) open();
              }}
            >
              {mixed && <td>{dayLabel(r.date, true)}</td>}
              {mixed && <td>{placeName(r.place)}</td>}
              <td>
                <button type="button" className="link" onClick={open}>
                  {r.raceNo}R
                </button>
                {r.hasMemo && <span className="memo-mark" role="img" aria-label="メモあり" />}
              </td>
              {!mixed && <td>{r.startTime}</td>}
              <td className="muted name">{r.raceName}</td>
              {r.hasResult ? (
                <Outcome race={r} mixed={mixed} />
              ) : (
                <td colSpan={5} className="muted">
                  結果はまだありません
                </td>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function Outcome({ race: r, mixed }: { race: RaceLine; mixed: boolean }) {
  if (r.voided) {
    return (
      <td colSpan={5} className="muted">
        不成立
      </td>
    );
  }
  const winners = r.top.filter((t) => t.finishOrder === 1);
  return (
    <>
      {[1, 2, 3].map((order) => (
        <td key={order}>
          {/* 同着なら、同じ欄に並べる */}
          {r.top
            .filter((t) => t.finishOrder === order)
            .map((t) => (
              <div key={t.carNo}>
                <Car no={t.carNo} /> <PlayerLink code={t.playerCode} name={t.playerName} />
              </div>
            ))}
        </td>
      ))}
      <td className="num">
        {winners.map((t) => (
          <div key={t.carNo}>{t.popularity ?? "-"}</div>
        ))}
      </td>
      <td className="num">
        {r.partial && <div className="muted">途中の結果</div>}
        {r.payouts.map((p, i) => (
          <div key={i}>
            {mixed && (
              <span className="muted">
                {betName(p.betType)} {p.combo && comboLabel(p.betType, p.combo.split("-"))}{" "}
              </span>
            )}
            {payoutLabel(p)}
            {p.popularity !== null && <small> {p.popularity}番人気</small>}
          </div>
        ))}
      </td>
    </>
  );
}
