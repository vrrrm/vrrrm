import { Activity, useContext, useState } from "react";
import { api, type SearchQuery, type SearchRow, type Trouble } from "../api";
import { Car, Choice, ErrorText, PlayerLink } from "../components";
import {
  BETS,
  dayLabel,
  finishLabel,
  meetingName,
  numberOf,
  PLACES,
  placeName,
  raceNotes,
  seconds,
  TRACKS,
} from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";
import RaceLines from "../RaceLines";
import Memos from "./Memos";

const BLANK = {
  player: "",
  favorites: false,
  carNo: "",
  handicap: "",
  place: "",
  from: "",
  to: "",
  raceName: "",
  distance: "",
  track: "",
  grade: "",
  nighter: "",
  memo: false,
  orderMin: "",
  orderMax: "",
  betType: "",
  minRefund: "",
  trouble: "" as Trouble | "",
};
type Form = typeof BLANK;
/** 文字を入れるか選ぶ項目と、印を付ける項目 */
type Field<T> = { [K in keyof Form]: Form[K] extends T ? K : never }[keyof Form];
const EIGHT = [1, 2, 3, 4, 5, 6, 7, 8];
const ORDERS = EIGHT.map((n) => [n, `${n}着`] as const);
const TROUBLES: readonly (readonly [Trouble, string])[] = [
  ["fall", "落車"],
  ["accident", "落車のほかの事故・失格"],
  ["absent", "欠車"],
  ["flying", "フライング"],
  ["startFoul", "スタート戒告など"],
  ["warned", "競走戒告"],
  ["retrial", "再試走"],
];
const CARS = EIGHT.map((n) => [n, `${n}号車`] as const);

/** 空欄は条件にしない */
function toQuery(form: Form): SearchQuery {
  return {
    player: form.player,
    place: numberOf(form.place),
    from: form.from,
    to: form.to,
    orderMin: numberOf(form.orderMin),
    orderMax: numberOf(form.orderMax),
    betType: form.betType,
    minRefund: numberOf(form.minRefund),
    favorites: form.favorites,
    memo: form.memo,
    distance: numberOf(form.distance),
    nighter: form.nighter,
    raceName: form.raceName.trim(),
    carNo: numberOf(form.carNo),
    handicap: numberOf(form.handicap),
    track: numberOf(form.track),
    grade: form.grade,
    trouble: form.trouble || undefined,
  };
}

const KINDS = [
  ["race", "レース"],
  ["memo", "メモ"],
] as const;

/** 結果の1行を、何にするか */
const UNITS = [
  ["run", "1走ずつ"],
  ["race", "1レースずつ"],
] as const;
type Unit = (typeof UNITS)[number][0];

async function find(query: SearchQuery, unit: Unit) {
  if (unit === "run") return { byRun: await api.search(query) };
  return { byRace: await api.searchRaces(query) };
}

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
  const { revision } = useShared();
  const { data: choices } = useQuery("choices", api.searchChoices, { revision });
  const [form, setForm] = useState<Form>(BLANK);
  const [submitted, setSubmitted] = useState<{ query: SearchQuery; count: number } | null>(null);
  const [unit, setUnit] = useState<Unit>("run");
  const { data, error } = useQuery(
    submitted && `${submitted.count}/${unit}`,
    () => find(submitted?.query ?? toQuery(BLANK), unit),
    { keep: true },
  );
  const page = data && (data.byRace ?? data.byRun);
  const field = (name: Field<string>) => ({
    value: form[name],
    onChange: (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value }),
  });
  const check = (name: Field<boolean>) => ({
    type: "checkbox",
    checked: form[name],
    onChange: (e: { target: { checked: boolean } }) => setForm({ ...form, [name]: e.target.checked }),
  });

  return (
    <section>
      <h2>レース検索</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setSubmitted({ query: toQuery(form), count: (submitted?.count ?? 0) + 1 });
        }}
      >
        <div className="row">
          <label>
            選手 <input placeholder="名前・カナ・コード" {...field("player")} />
          </label>
          <label className="check">
            <input {...check("favorites")} /> お気に入りの選手
          </label>
          <Choice label="車番" options={CARS} {...field("carNo")} />
          <Choice label="ハンデ" options={(choices?.handicaps ?? []).map((m) => [m, `${m}m`])} {...field("handicap")} />
        </div>
        <div className="row">
          <Choice label="場" none="全場" options={PLACES} {...field("place")} />
          <label>
            期間 <input type="date" aria-label="開始日" {...field("from")} />
          </label>
          <label>
            〜 <input type="date" aria-label="終了日" {...field("to")} />
          </label>
          <Choice label="グレード" options={(choices?.grades ?? []).map((name) => [name, name])} {...field("grade")} />
          <Choice label="ナイター" options={(choices?.nighters ?? []).map((name) => [name, name])} {...field("nighter")} />
        </div>
        <div className="row">
          <label>
            レース名 <input placeholder="優勝戦 など" {...field("raceName")} />
          </label>
          <Choice label="距離" options={(choices?.distances ?? []).map((m) => [m, `${m}m`])} {...field("distance")} />
          <Choice label="走路状態" options={Object.entries(TRACKS)} {...field("track")} />
          <Choice label="事故・反則" options={TROUBLES} {...field("trouble")} />
          <label className="check">
            <input {...check("memo")} /> メモのあるレース
          </label>
        </div>
        <div className="row">
          <Choice label="着順" aria-label="着順の上" options={ORDERS} {...field("orderMin")} />
          <Choice label="〜" aria-label="着順の下" options={ORDERS} {...field("orderMax")} />
          <Choice label="払戻" aria-label="賭式" none="どの賭式でも" options={BETS} {...field("betType")} />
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
        </div>
      </form>
      <p className="muted">
        条件がすべて空なら、集めた結果を新しい順に出します。日付やレースの行を押すと、レースを開きます。「1レースずつ」にすると、条件に合う走のあるレースを、着順や払戻と一緒に1行で出します。
      </p>
      <div className="chips">
        {UNITS.map(([key, label]) => (
          <button key={key} type="button" aria-current={unit === key || undefined} onClick={() => setUnit(key)}>
            {label}
          </button>
        ))}
      </div>
      <ErrorText>{error}</ErrorText>
      {page && (
        <>
          <p>
            {page.hasMore
              ? `条件に合うものが多いので、新しい ${page.rows.length.toLocaleString()} 件だけを出しています。`
              : `${page.rows.length.toLocaleString()} 件`}
          </p>
          {data.byRace ? (
            <RaceLines mixed rows={data.byRace.rows} onOpen={openRace} />
          ) : (
            <Runs rows={data.byRun.rows} />
          )}
        </>
      )}
    </section>
  );
}

/** 1人の1走を1行で出す */
function Runs({ rows }: { rows: SearchRow[] }) {
  const { openRace } = useContext(LinksContext);
  return (
    <table className="found">
      <thead>
        <tr>
          <th>日付</th>
          <th>場</th>
          <th>R</th>
          <th>開催</th>
          <th>レース名</th>
          <th>着</th>
          <th>車</th>
          <th>選手</th>
          <th className="num">タイム</th>
          <th className="num">ST</th>
          <th>備考</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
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
            <td className="muted" title={r.title ?? undefined}>
              {r.title && meetingName(r.title)}
            </td>
            <td className="muted">{r.raceName}</td>
            <td>{finishLabel(r.finishOrder, r.accidentName)}</td>
            <td>
              <Car no={r.carNo} />
            </td>
            <td>
              <PlayerLink code={r.playerCode} name={r.playerName} />
            </td>
            <td className="num">{seconds(r.raceMs, 3)}</td>
            <td className="num">{seconds(r.stMs, 2)}</td>
            <td>{raceNotes(r)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
