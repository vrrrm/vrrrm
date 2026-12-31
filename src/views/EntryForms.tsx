import type { EntryForm, RaceDetail } from "../api";
import { Car, PlayerLink } from "../components";
import { orderCounts, percent, seconds, tightName } from "../format";

type Entry = RaceDetail["entries"][number];
type Column = readonly [label: string, value: (form: EntryForm) => React.ReactNode];
type Group = readonly [label: string, columns: readonly Column[]];

const count = (n: number | null) => n?.toLocaleString() ?? "";

const track = (share: EntryForm["good"]) =>
  share && (
    <>
      {percent(share.rate2)}{" "}
      <small className="muted">
        {share.hits}/{share.runs}
      </small>
    </>
  );

const RECENT: readonly Group[] = [
  [
    "近10走",
    [
      ["着順", (f) => f.last10 && orderCounts(f.last10)],
      ["2連対率", (f) => percent(f.last10Rate2)],
      ["3連対率", (f) => percent(f.last10Rate3)],
    ],
  ],
  [
    "近90日",
    [
      ["平均ST", (f) => seconds(f.stMs, 2)],
      ["試走", (f) => seconds(f.trialMs, 2)],
      ["競走", (f) => seconds(f.raceMs, 3)],
      ["偏差", (f) => seconds(f.gapMs, 3)],
      [
        "最高",
        (f) =>
          f.bestMs !== null && (
            <>
              {seconds(f.bestMs, 3)} <small className="muted">{tightName(f.bestPlace ?? "")}</small>
            </>
          ),
      ],
    ],
  ],
  [
    "近180日の2連対率",
    [
      ["良走路", (f) => track(f.good)],
      ["湿走路", (f) => track(f.wet)],
    ],
  ],
];

const CAREER: readonly Group[] = [
  [
    "今年",
    [
      ["優勝", (f) => count(f.yearWins)],
      ["優出", (f) => count(f.yearFinals)],
    ],
  ],
  [
    "通算",
    [
      ["優勝", (f) => count(f.wins)],
      ["1着", (f) => f.places && count(f.places[0])],
      ["2着", (f) => f.places && count(f.places[1])],
      ["3着", (f) => f.places && count(f.places[2])],
      ["1着率", (f) => percent(f.rate1)],
      ["2連対率", (f) => percent(f.rate2)],
      ["3連対率", (f) => percent(f.rate3)],
    ],
  ],
];

/** 出走表に付いてくる近況。出走表を集めてあれば、公式サイトに送らずに出せる */
export default function EntryForms({ entries }: { entries: Entry[] }) {
  if (entries.every((e) => e.form === null)) return null;
  return (
    <>
      <h4>近況</h4>
      <p className="muted">
        このレースの日の値です。着順は、1着-2着-3着-着外の数です。試走、競走、最高は良走路だけの値で、偏差は平均競走から平均試走を引いたものです。
      </p>
      <FormTable className="form" entries={entries} groups={RECENT} />
      <h4>今年と通算の成績</h4>
      <FormTable className="career" entries={entries} groups={CAREER} />
    </>
  );
}

function FormTable({ className, entries, groups }: { className: string; entries: Entry[]; groups: readonly Group[] }) {
  return (
    <div className="wide">
      <table className={`grouped ${className}`}>
        <thead>
          <tr>
            <th rowSpan={2}>車</th>
            <th rowSpan={2}>選手</th>
            {groups.map(([label, columns]) => (
              <th key={label} colSpan={columns.length} scope="colgroup">
                {label}
              </th>
            ))}
          </tr>
          <tr>
            {groups.flatMap(([group, columns]) =>
              columns.map(([label], i) => (
                <th key={`${group}/${label}`} className={i === 0 ? "num first" : "num"}>
                  {label}
                </th>
              )),
            )}
          </tr>
        </thead>
        <tbody>
          {entries.map((e) => (
            <tr key={e.carNo} className={e.absent ? "absent" : undefined}>
              <td>
                <Car no={e.carNo} />
              </td>
              <td>
                <PlayerLink code={e.playerCode} name={e.playerName} />
              </td>
              {groups.flatMap(([group, columns]) =>
                columns.map(([label, value], i) => (
                  <td key={`${group}/${label}`} className={i === 0 ? "num first" : "num"}>
                    {(e.form && value(e.form)) || "-"}
                  </td>
                )),
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
