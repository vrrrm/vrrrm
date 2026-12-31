import type { PaceStats, PlayerStats, RunFilter, TrackStats } from "../api";
import { Choice } from "../components";
import { numberOf, PLACES, rate, seconds, signed, trackLabel, TRACKS } from "../format";

export const BLANK = { from: "", to: "", place: "", track: "", handicap: "" };
export type Filter = typeof BLANK;

export const isFiltered = (filter: Filter) => Object.values(filter).some(Boolean);

export const runFilter = ({ from, to, place, track, handicap }: Filter): RunFilter => ({
  from,
  to,
  place: numberOf(place),
  track: numberOf(track),
  handicap: numberOf(handicap),
});

interface FilterProps {
  title: string;
  filter: Filter;
  onChange: (filter: Filter) => void;
  handicaps: number[];
}

/** 下に出すものすべてに、同じ条件を使う */
export function FilterForm({ title, filter, onChange, handicaps }: FilterProps) {
  const field = (name: keyof Filter) => ({
    value: filter[name],
    onChange: (e: { target: { value: string } }) => onChange({ ...filter, [name]: e.target.value }),
  });
  return (
    <>
      <h4>{title}</h4>
      <div className="row filter">
        <label>
          期間 <input type="date" aria-label="戦績の開始日" {...field("from")} />
        </label>
        <label>
          〜 <input type="date" aria-label="戦績の終了日" {...field("to")} />
        </label>
        <Choice label="場" aria-label="戦績の場" none="全場" options={PLACES} {...field("place")} />
        <Choice label="走路状態" aria-label="戦績の走路状態" options={Object.entries(TRACKS)} {...field("track")} />
        <Choice
          label="ハンデ"
          aria-label="戦績のハンデ"
          options={handicaps.map((m) => [m, `${m}m`])}
          {...field("handicap")}
        />
        <button type="button" onClick={() => onChange(BLANK)} disabled={!isFiltered(filter)}>
          条件を消す
        </button>
      </div>
      {filter.handicap !== "" && (
        <p className="muted">ハンデが分かるのは、レースごと集めた分だけです。出走表に付いていた過去成績は入りません。</p>
      )}
    </>
  );
}

export const statFacts = (s: PlayerStats): [label: string, value: string][] => [
  ["出走", String(s.runs)],
  ["1着", String(s.first)],
  ["2着", String(s.top2 - s.first)],
  ["3着", String(s.top3 - s.top2)],
  ["1着率", rate(s.first, s.runs)],
  ["2連対率", rate(s.top2, s.runs)],
  ["3連対率", rate(s.top3, s.runs)],
  ["事故・失格", String(s.accidents)],
  ["平均ST", seconds(s.avgStMs, 2) || "-"],
  ["平均タイム", seconds(s.avgRaceMs, 3) || "-"],
];

/** 1人分の行。2人を比べるときは、名前を付けて2つ渡す */
interface Side<T> {
  name?: string;
  rows: T[];
}

/** 同じ区分の行を、人の順に並べる。片方にしかない区分も出す。不明の区分は最後 */
function paired<T>(sides: Side<T>[], key: (row: T) => number | null) {
  const keys = [...new Set(sides.flatMap((s) => s.rows.map(key)))];
  keys.sort((a, b) => (a ?? Infinity) - (b ?? Infinity));
  return keys.flatMap((k) => sides.map((s, i) => ({ key: k, i, name: s.name, row: s.rows.find((r) => key(r) === k) })));
}

interface PairedProps<T> {
  className: string;
  /** 区分の見出し。表の見出しでは空にすることもある */
  head: string;
  /** 最初の列は、走の数 */
  columns: readonly (readonly [label: string, value: (row: T) => string])[];
  sides: Side<T>[];
  keyOf: (row: T) => number | null;
  label: (key: number | null) => string;
}

function Paired<T>({ className, head, columns, sides, keyOf, label }: PairedProps<T>) {
  const several = sides.length > 1;
  return (
    <table className={className}>
      <thead>
        <tr>
          <th>{head}</th>
          {several && <th>選手</th>}
          {columns.map(([title]) => (
            <th key={title} className="num">
              {title}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {paired(sides, keyOf).map(({ key, i, name, row }) => (
          <tr key={`${key}/${i}`}>
            {i === 0 && <td rowSpan={several ? sides.length : undefined}>{label(key)}</td>}
            {several && <td>{name}</td>}
            {columns.map(([title, value], column) => (
              <td key={title} className="num">
                {row ? value(row) : column === 0 ? "0" : "-"}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** 走路状態は、発走したときのもの */
export function Tracks({ sides }: { sides: Side<TrackStats>[] }) {
  if (sides.every((s) => s.rows.length === 0)) return null;
  return (
    <>
      <h4>走路状態ごと</h4>
      <Paired
        className="tracks"
        head=""
        sides={sides}
        keyOf={(t) => t.situation}
        label={(code) => trackLabel(code) || (code === null ? "不明" : `不明(コード ${code})`)}
        columns={[
          ["出走", (t) => String(t.runs)],
          ["1着率", (t) => rate(t.first, t.runs)],
          ["2連対率", (t) => rate(t.top2, t.runs)],
          ["3連対率", (t) => rate(t.top3, t.runs)],
          ["平均試走", (t) => seconds(t.avgTrialMs, 2) || "-"],
          ["平均タイム", (t) => seconds(t.avgRaceMs, 3) || "-"],
          ["試走との差", (t) => seconds(t.avgGapMs, 3) || "-"],
          ["平均ST", (t) => seconds(t.avgStMs, 2) || "-"],
        ]}
      />
      <p className="muted">
        出走表に付いてくる過去成績は、直近の走に、湿走路などの直近の走を足したものです。出走の数は、実際に走った割合とは違います。
        「試走との差」は、走ごとに競走タイムから試走タイムを引いて、平均したものです。
      </p>
    </>
  );
}

/** 1周目からの順位の動き */
export function Pace({ sides }: { sides: Side<PaceStats>[] }) {
  const counts = sides.map((s) => s.rows.reduce((sum, r) => sum + r.runs, 0));
  if (counts.every((n) => n === 0)) return null;
  return (
    <>
      <h4>レース運び(周回ごとの順位がある {counts.join(" 走と ")} 走)</h4>
      <Paired
        className="pace"
        head="ハンデ"
        sides={sides}
        keyOf={(r) => r.handicap}
        label={(m) => (m === null ? "不明" : `${m}m`)}
        columns={[
          ["走", (r) => String(r.runs)],
          ["1周目の順位", (r) => r.avgFirstRank.toFixed(1)],
          ["上げた順位", (r) => signed(r.avgGain)],
          ["先頭の周", (r) => `${r.ledLaps} / ${r.laps}`],
        ]}
      />
      <p className="muted">
        順位は平均です。「上げた順位」は、1周目の終わりからゴールまでの分で、下げたときは負の数になります。途中でやめた走は入れていません。「先頭の周」は、先頭で終えた周の数と、走った周の数です。
      </p>
    </>
  );
}
