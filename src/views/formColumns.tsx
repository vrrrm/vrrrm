import type { EntryForm } from "../api";
import { orderCounts, percent, seconds, tightName } from "../format";
import type { SortColumn } from "../sort";

interface Column extends SortColumn<EntryForm> {
  label: string;
  show: (form: EntryForm) => React.ReactNode;
}
export type Group = readonly [label: string, columns: readonly Column[]];

/** 大きいほうが良い数と率。空なら何も出さない */
const count = (label: string, value: (form: EntryForm) => number | null): Column => ({
  label,
  value,
  high: true,
  show: (f) => value(f)?.toLocaleString() ?? "",
});
const rate = (label: string, value: (form: EntryForm) => number | null): Column => ({
  label,
  value,
  high: true,
  show: (f) => percent(value(f)),
});
/** 小さいほうが良いタイム */
const time = (label: string, digits: 2 | 3, value: (form: EntryForm) => number | null): Column => ({
  label,
  value,
  show: (f) => seconds(value(f), digits),
});
const track = (label: string, share: (form: EntryForm) => EntryForm["good"]): Column => ({
  label,
  value: (f) => share(f)?.rate2 ?? null,
  high: true,
  show: (f) => {
    const s = share(f);
    return (
      s && (
        <>
          {percent(s.rate2)}{" "}
          <small className="muted">
            {s.hits}/{s.runs}
          </small>
        </>
      )
    );
  },
});

export const RECENT: readonly Group[] = [
  [
    "近10走",
    [
      {
        label: "着順",
        // 1着の多い順。同じなら、2着、3着の多い順。どれも10回までしかない
        value: (f) => f.last10 && f.last10.slice(0, 3).reduce((sum, n) => sum * 100 + n, 0),
        high: true,
        show: (f) => f.last10 && orderCounts(f.last10),
      },
      rate("2連対率", (f) => f.last10Rate2),
      rate("3連対率", (f) => f.last10Rate3),
    ],
  ],
  [
    "近90日",
    [
      time("平均ST", 2, (f) => f.stMs),
      time("試走", 2, (f) => f.trialMs),
      time("競走", 3, (f) => f.raceMs),
      time("偏差", 3, (f) => f.gapMs),
      {
        label: "最高",
        value: (f) => f.bestMs,
        show: (f) =>
          f.bestMs !== null && (
            <>
              {seconds(f.bestMs, 3)} <small className="muted">{tightName(f.bestPlace ?? "")}</small>
            </>
          ),
      },
    ],
  ],
  ["近180日の2連対率", [track("良走路", (f) => f.good), track("湿走路", (f) => f.wet)]],
];

export const CAREER: readonly Group[] = [
  ["今年", [count("優勝", (f) => f.yearWins), count("優出", (f) => f.yearFinals)]],
  [
    "通算",
    [
      count("優勝", (f) => f.wins),
      count("1着", (f) => f.places && f.places[0]),
      count("2着", (f) => f.places && f.places[1]),
      count("3着", (f) => f.places && f.places[2]),
      rate("1着率", (f) => f.rate1),
      rate("2連対率", (f) => f.rate2),
      rate("3連対率", (f) => f.rate3),
    ],
  ],
];

/** 同じ名前の列があるので、上の段の見出しと合わせて呼ぶ */
export const columnKey = (group: string, label: string) => `${group}の${label}`;

export const FORM_COLUMNS: ReadonlyMap<string, SortColumn<EntryForm>> = new Map(
  [...RECENT, ...CAREER].flatMap(([group, columns]) => columns.map((c) => [columnKey(group, c.label), c] as const)),
);
