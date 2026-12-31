import { Activity, useContext, useState } from "react";
import { api, type SearchQuery } from "../api";
import { Car, ErrorText, PlayerLink } from "../components";
import { BETS, dayLabel, finishLabel, PLACES, placeName, seconds } from "../format";
import { LinksContext, useQuery } from "../hooks";
import Memos from "./Memos";

const BLANK = { player: "", place: "", from: "", to: "", orderMin: "", orderMax: "", betType: "", minRefund: "" };
const ORDERS = [1, 2, 3, 4, 5, 6, 7, 8];

/** 空欄は条件にしない */
function toQuery(form: typeof BLANK): SearchQuery {
  const number = (s: string) => (s === "" ? undefined : Number(s));
  return {
    player: form.player,
    place: number(form.place),
    from: form.from,
    to: form.to,
    orderMin: number(form.orderMin),
    orderMax: number(form.orderMax),
    betType: form.betType,
    minRefund: number(form.minRefund),
  };
}

const KINDS = [
  ["race", "レース"],
  ["memo", "メモ"],
] as const;

export default function Search() {
  const [kind, setKind] = useState<(typeof KINDS)[number][0]>("race");
  const views = { race: <RaceSearch />, memo: <Memos /> };
  return (
    <>
      <div className="chips kinds">
        {KINDS.map(([key, label]) => (
          <button key={key} type="button" aria-current={kind === key || undefined} onClick={() => setKind(key)}>
            {label}
          </button>
        ))}
      </div>
      {/* 隠すだけにして、入れた条件を残す */}
      {KINDS.map(([key]) => (
        <Activity key={key} mode={kind === key ? "visible" : "hidden"}>
          {views[key]}
        </Activity>
      ))}
    </>
  );
}

function RaceSearch() {
  const { openRace } = useContext(LinksContext);
  const [form, setForm] = useState(BLANK);
  const [submitted, setSubmitted] = useState<{ query: SearchQuery; count: number } | null>(null);
  const { data, error } = useQuery(
    submitted && String(submitted.count),
    () => api.search(submitted?.query ?? {}),
    { keep: true },
  );
  const field = (name: keyof typeof BLANK) => ({
    value: form[name],
    onChange: (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value }),
  });

  return (
    <section>
      <h2>レース検索</h2>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          setSubmitted({ query: toQuery(form), count: (submitted?.count ?? 0) + 1 });
        }}
      >
        <label>
          選手 <input placeholder="名前・カナ・コード" {...field("player")} />
        </label>
        <label>
          場{" "}
          <select {...field("place")}>
            <option value="">全場</option>
            {PLACES.map(([code, name]) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <label>
          期間 <input type="date" aria-label="開始日" {...field("from")} />
        </label>
        <label>
          〜 <input type="date" aria-label="終了日" {...field("to")} />
        </label>
        <label>
          着順{" "}
          <select aria-label="着順の上" {...field("orderMin")}>
            <option value="">指定なし</option>
            {ORDERS.map((n) => (
              <option key={n} value={n}>
                {n}着
              </option>
            ))}
          </select>
        </label>
        <label>
          〜{" "}
          <select aria-label="着順の下" {...field("orderMax")}>
            <option value="">指定なし</option>
            {ORDERS.map((n) => (
              <option key={n} value={n}>
                {n}着
              </option>
            ))}
          </select>
        </label>
        <label>
          払戻{" "}
          <select aria-label="賭式" {...field("betType")}>
            <option value="">どの賭式でも</option>
            {BETS.map(([code, name]) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
        </label>
        <label>
          <input type="number" min={0} step={10} className="yen" aria-label="最低の払戻額" {...field("minRefund")} />{" "}
          円以上
        </label>
        <button type="submit" className="primary">
          検索
        </button>
        <button type="button" onClick={() => setForm(BLANK)}>
          条件を消す
        </button>
      </form>
      <p className="muted">条件がすべて空なら、集めた結果を新しい順に出します。日付を押すとレースを開きます。</p>
      <ErrorText>{error}</ErrorText>
      {data && (
        <>
          <p>
            {data.hasMore
              ? `条件に合うものが多いので、新しい ${data.rows.length.toLocaleString()} 件だけを出しています。`
              : `${data.rows.length.toLocaleString()} 件`}
          </p>
          <table className="found">
            <thead>
              <tr>
                <th>日付</th>
                <th>場</th>
                <th>R</th>
                <th>開催</th>
                <th>着</th>
                <th>車</th>
                <th>選手</th>
                <th className="num">タイム</th>
                <th className="num">ST</th>
              </tr>
            </thead>
            <tbody>
              {data.rows.map((r) => (
                <tr key={`${r.place}/${r.date}/${r.raceNo}/${r.carNo}`}>
                  <td>
                    <button
                      type="button"
                      className="link"
                      onClick={() => openRace({ place: r.place, date: r.date, raceNo: r.raceNo })}
                    >
                      {dayLabel(r.date, true)}
                    </button>
                  </td>
                  <td>{placeName(r.place)}</td>
                  <td>{r.raceNo}R</td>
                  <td className="muted">{r.title}</td>
                  <td>{finishLabel(r.finishOrder, r.accidentName)}</td>
                  <td>
                    <Car no={r.carNo} />
                  </td>
                  <td>
                    <PlayerLink code={r.playerCode} name={r.playerName} />
                  </td>
                  <td className="num">{seconds(r.raceMs, 3)}</td>
                  <td className="num">{seconds(r.stMs, 2)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}
