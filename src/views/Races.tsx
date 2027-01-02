import { useCallback, useRef, useState } from "react";
import { api, type DayDetail, type DayRow, type OddsGaps as OddsGapList, type RaceRef } from "../api";
import { CollectButton, ErrorText, FetchButton } from "../components";
import {
  dayLabel,
  hasAllResults,
  meetingName,
  missingOdds,
  monthLabel,
  PLACES,
  placeName,
  progressLabel,
  requestCount,
} from "../format";
import { useArrows, useQuery, useShared } from "../hooks";
import type { Sort } from "../sort";
import RaceLines from "../RaceLines";
import { FirstSteps, useNothingYet } from "./FirstSteps";
import Meeting from "./Meeting";
import RacePane, { toTitle } from "./RacePane";

interface Props {
  race: RaceRef | null;
  onSelect: (race: RaceRef) => void;
}

export default function Races({ race, onSelect }: Props) {
  const { revision } = useShared();
  const [place, setPlace] = useState<number | null>(null);
  /** 押して開け閉めした月。触っていなければ、いちばん新しい月と、選んだ日の月だけを開く */
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  /** 一覧で探す日 */
  const [target, setTarget] = useState("");
  const { data: months, error } = useQuery(`months/${place}`, () => api.dayMonths(place), { revision, keep: true });
  const nothing = useNothingYet();
  const isOpen = (month: string) =>
    toggled[month] ?? (month === months?.[0]?.month || month === race?.date.slice(0, 7));
  const found = months?.some((m) => m.dates.includes(target));
  const jump = (date: string) => {
    setTarget(date);
    if (date) setToggled({ ...toggled, [date.slice(0, 7)]: true });
  };
  return (
    <section className="split">
      <aside>
        <div className="heading">
          <h2>開催一覧</h2>
          <select
            aria-label="場"
            value={place ?? ""}
            onChange={(e) => setPlace(e.target.value ? Number(e.target.value) : null)}
          >
            <option value="">全場</option>
            {PLACES.map(([code, name]) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
        </div>
        <details>
          <summary>最近の開催の一覧を取る</summary>
          <p className="muted">押した場の一覧だけを取ります(1件)。レースの中身は取りません。</p>
          <div className="row">
            {PLACES.map(([code, name]) => (
              <FetchButton key={code} jobs={[`hold/recent/${code}`]} onFetch={() => api.fetchRecent(code)}>
                {name}
              </FetchButton>
            ))}
          </div>
        </details>
        <ErrorText>{error}</ErrorText>
        <Gaps place={place} race={race} onSelect={onSelect} />
        {months?.length === 0 && (
          <p className="muted">
            まだ開催がありません。「最近の開催の一覧を取る」か「データ収集」から集めてください。
          </p>
        )}
        {!!months?.length && (
          <label className="row">
            日付へ移る{" "}
            <input
              type="date"
              value={target}
              min={months.at(-1)?.dates.at(-1)}
              max={months[0]?.dates[0]}
              onChange={(e) => jump(e.target.value)}
            />
            {target && !found && <small role="status">この日の開催は、一覧にありません。</small>}
          </label>
        )}
        {months?.map(({ month, count }) => (
          <div key={month}>
            <button
              type="button"
              className="month"
              aria-expanded={isOpen(month)}
              onClick={() => setToggled({ ...toggled, [month]: !isOpen(month) })}
            >
              {monthLabel(month)} <small>{count} 日分</small>
            </button>
            {isOpen(month) && <MonthDays place={place} month={month} race={race} target={target} onSelect={onSelect} />}
          </div>
        ))}
      </aside>
      <div className="content">
        {race ? (
          <DayPane race={race} onSelect={onSelect} />
        ) : nothing ? (
          <FirstSteps />
        ) : (
          <p className="muted">左の一覧から開催日を選んでください。</p>
        )}
      </div>
    </section>
  );
}

interface MonthProps {
  place: number | null;
  month: string;
  race: RaceRef | null;
  /** 見つけて、見えるところまで動かす日 */
  target: string;
  onSelect: (race: RaceRef) => void;
}

const show = (heading: HTMLElement | null) => heading?.scrollIntoView({ block: "start" });

function MonthDays({ place, month, race, target, onSelect }: MonthProps) {
  const { revision } = useShared();
  const { data, error } = useQuery(`${place}/${month}`, () => api.days(place, month), { revision, keep: true });
  return (
    <>
      <ErrorText>{error}</ErrorText>
      {[...Map.groupBy(data ?? [], (d) => d.date)].map(([date, days]) => (
        <div key={date}>
          <h3 className="date" ref={date === target ? show : undefined} aria-current={date === target ? "date" : undefined}>
            {dayLabel(date, true)}
          </h3>
          {days.map((d) => (
            <DayButton
              key={d.place}
              day={d}
              current={race?.place === d.place && race?.date === d.date}
              onClick={() => onSelect({ place: d.place, date: d.date })}
            />
          ))}
        </div>
      ))}
    </>
  );
}

/** 足りない日の、はじめに出す数。集めはじめたときは、何十日もある */
const GAPS = 5;
/** 1度に集める日数。1日に送れる数を使い切ると、その日のレースも取れなくなるので、半分までにする */
const BULK = 20;

/**
 * オッズか結果の足りない日。開催の一覧より上に出す。
 * 並べると、集めた開催が画面の外に押し出されるので、畳んで日の数だけにもできる
 */
function Gaps({ place, ...list }: { place: number | null } & ListProps) {
  const { revision, touch } = useShared();
  const [failed, setFailed] = useState<string | null>(null);
  const { data: odds, error } = useQuery(`gaps/${place}`, () => api.oddsGaps(place), { revision, keep: true });
  const { data: results, error: resultError } = useQuery(`results/${place}`, () => api.resultGaps(place), {
    revision,
    keep: true,
  });
  if (error ?? resultError) return <ErrorText>{error ?? resultError}</ErrorText>;
  if (!odds || !results) return null;
  const hasOdds = odds.days.length + odds.older > 0;
  if (!hasOdds && results.length === 0) return null;
  const counts = [hasOdds && `オッズ ${odds.days.length} 日`, results.length > 0 && `結果 ${results.length} 日`];
  const change = (save: Promise<void>) => {
    setFailed(null);
    save.then(touch, (e) => setFailed(String(e)));
  };
  return (
    <div className="gaps">
      <button type="button" className="month" aria-expanded={odds.open} onClick={() => change(api.setGapsOpen(!odds.open))}>
        足りない日 <small>{counts.filter(Boolean).join("、")}</small>
      </button>
      <ErrorText>{failed}</ErrorText>
      {odds.open && hasOdds && (
        <OddsGaps {...list} place={place} gaps={odds} onWithin={(days) => change(api.setGapDays(days))} />
      )}
      {odds.open && results.length > 0 && <ResultGaps {...list} days={results} />}
    </div>
  );
}

interface OddsGapProps extends ListProps {
  place: number | null;
  gaps: OddsGapList;
  onWithin: (days: number | null) => void;
}

/** オッズは後から取れなくなるかもしれないので、まだ集めていない日と欠けている日を並べる */
function OddsGaps({ place, gaps: { within, choices, days, older }, onWithin, ...list }: OddsGapProps) {
  return (
    <div className="missing-odds">
      <h3 className="date">オッズが足りない日 {days.length} 日(古い順)</h3>
      <label className="row">
        並べる範囲{" "}
        <select
          value={within ?? ""}
          onChange={(e) => onWithin(e.target.value === "" ? null : Number(e.target.value))}
        >
          {choices.map((n) => (
            <option key={n} value={n}>
              {n} 日前まで
            </option>
          ))}
          <option value="">見つかったすべて</option>
        </select>
      </label>
      <p className="muted">
        {older > 0 && `これより前にも ${older} 日あります。`}
        {days.length > 0 &&
          "公式サイトにいつまで残るかは分かっていないので、早めに集めてください。未収集の日は、集めた出走表の過去成績などから見つけたものです。"}
        {within === null && "70 日より前のオッズが取れるかは、まだ確かめていません。"}
      </p>
      {days.length > 0 && <CollectGaps place={place} days={days.slice(0, BULK)} rest={days.length > BULK} />}
      <GapDays
        {...list}
        days={days}
        fewer="古い日だけにする"
        label={(d) => (d.races === 0 ? "未収集" : `オッズ ${d.odds}/${d.odds + missingOdds(d)}R`)}
      />
    </div>
  );
}

/** 結果が途中のままの日は、月を畳むと見えないので、ここに出す。後からでも取れるので、まとめて集めるボタンは置かない */
function ResultGaps({ days, ...list }: { days: DayRow[] } & ListProps) {
  return (
    <>
      <h3 className="date">結果が足りない日 {days.length} 日</h3>
      <p className="muted">途中の結果のままか、まだ結果のないレースがあります。日を開くと、足りない分を集められます。</p>
      <GapDays {...list} days={days} fewer="新しい日だけにする" label={(d) => `結果 ${d.results}/${d.races}R`} />
    </>
  );
}

interface ListProps {
  race: RaceRef | null;
  onSelect: (race: RaceRef) => void;
}

interface GapProps extends ListProps {
  days: DayRow[];
  /** 何が足りないか */
  label: (day: DayRow) => string;
  /** はじめの数だけに戻すボタンの名前 */
  fewer: string;
}

function GapDays({ days, label, fewer, race, onSelect }: GapProps) {
  const [all, setAll] = useState(false);
  const more = days.length - GAPS;
  return (
    <>
      {(all ? days : days.slice(0, GAPS)).map((d) => (
        <button
          key={`${d.place}/${d.date}`}
          type="button"
          className="item"
          aria-current={(race?.place === d.place && race?.date === d.date) || undefined}
          onClick={() => onSelect({ place: d.place, date: d.date })}
        >
          <strong>{placeName(d.place)}</strong>
          <span>{dayLabel(d.date)}</span>
          <span className="tag">{label(d)}</span>
        </button>
      ))}
      {more > 0 && (
        <button type="button" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? fewer : `ほかの ${more} 日も出す`}
        </button>
      )}
    </>
  );
}

/** 何件送ることになるかを、押す前に出す */
function CollectGaps({ place, days, rest }: { place: number | null; days: DayRow[]; rest: boolean }) {
  const count = days.reduce((sum, d) => sum + requestCount(d), 0);
  return (
    <CollectButton count={count} onCollect={() => api.collectGaps(place, days.length)}>
      {rest && "古い "}
      {days.length} 日分をまとめて集める
    </CollectButton>
  );
}

function DayButton({ day: d, current, onClick }: { day: DayRow; current: boolean; onClick: () => void }) {
  return (
    <button type="button" className="item" aria-current={current || undefined} onClick={onClick}>
      <strong>{placeName(d.place)}</strong>
      <span className="muted" title={d.title ?? undefined}>
        {[d.gradeName ?? (d.title && meetingName(d.title)), d.dayNo && `${d.dayNo}日目`].filter(Boolean).join(" ")}
      </span>
      <span className="tag">{progressLabel(d)}</span>
    </button>
  );
}

function DayPane({ race, onSelect }: { race: RaceRef; onSelect: (race: RaceRef) => void }) {
  const { revision } = useShared();
  const [bet, setBet] = useState("tns");
  /** 出走表と近況の並べ方と、節のまとめの並べ方 */
  const [sort, setSort] = useState<Sort | null>(null);
  const [meetingSort, setMeetingSort] = useState<Sort | null>(null);
  /** 開いているレースの中の見出し */
  const [titles, setTitles] = useState<string[]>([]);
  const changeTitles = useCallback(
    // 中身を読み直すたびに届くので、同じなら描き直さない
    (next: string[]) => setTitles((now) => (now.join("/") === next.join("/") ? now : next)),
    [],
  );
  const bar = useRef<HTMLDivElement>(null);
  const { data, error } = useQuery(`${race.place}/${race.date}`, () => api.day(race.place, race.date), { revision });
  const { raceNo } = race;
  const at = data?.races.findIndex((r) => r.raceNo === raceNo) ?? -1;
  const before = data?.races[at - 1]?.raceNo;
  // 一覧の次は、最初のレース
  const after = raceNo !== undefined && at < 0 ? undefined : data?.races[at + 1]?.raceNo;
  const open = (to: number | undefined) => to !== undefined && onSelect({ place: race.place, date: race.date, raceNo: to });
  useArrows(() => open(before), () => open(after));
  const move = (to: DayDetail["prev"], label: string) => (
    <button
      type="button"
      disabled={!to}
      title={to ? `${placeName(to.place)} ${dayLabel(to.date)}` : "ありません"}
      onClick={() => to && onSelect(to)}
    >
      {label}
    </button>
  );
  return (
    <>
      <div className="heading">
        {move(data?.prev ?? null, "‹ 前の開催")}
        <h2>
          {placeName(race.place)} {dayLabel(race.date, true)}
          {data?.day.dayNo && <small> {data.day.dayNo}日目</small>}
        </h2>
        {move(data?.next ?? null, "次の開催 ›")}
        {data?.inMeeting && (
          <button
            type="button"
            className="toggle"
            aria-pressed={!!race.meeting}
            title="初日から最終日までの着順を、選手ごとに並べます"
            onClick={() => onSelect({ place: race.place, date: race.date, meeting: !race.meeting })}
          >
            節のまとめ
          </button>
        )}
      </div>
      {data?.day.title && <p className="muted">{data.day.title}</p>}
      <ErrorText>{error}</ErrorText>
      {data === null && <p>この日のデータはありません。</p>}
      {data && <CollectDay {...data} />}
      {/* 節のまとめは長いので、レースの並びの代わりに、表の見出しを固定する */}
      <div className={race.meeting ? undefined : "bar"} ref={bar}>
        <div className="chips races">
          <button type="button" disabled={before === undefined} title="← キーでも移れます" onClick={() => open(before)}>
            ← 前のレース
          </button>
          {!!data?.races.length && (
            <button
              type="button"
              aria-current={(raceNo === undefined && !race.meeting) || undefined}
              title="この日の結果を1つの表で見る"
              onClick={() => onSelect({ place: race.place, date: race.date })}
            >
              一覧
            </button>
          )}
          {data?.races.map((r) => (
            <button
              key={r.raceNo}
              type="button"
              aria-current={r.raceNo === raceNo || undefined}
              title={[r.startTime, r.raceName, r.hasMemo && "(メモあり)"].filter(Boolean).join(" ")}
              onClick={() => open(r.raceNo)}
            >
              {r.raceNo}R
              {r.hasMemo && <span className="memo-mark" role="img" aria-label="メモあり" />}
            </button>
          ))}
          <button type="button" disabled={after === undefined} title="→ キーでも移れます" onClick={() => open(after)}>
            次のレース →
          </button>
        </div>
        {raceNo !== undefined && titles.length > 0 && (
          <nav className="titles" aria-label="このレースの中の移動">
            {titles.map((title) => (
              <button key={title} type="button" className="link" onClick={() => toTitle(bar.current, title)}>
                {title}
              </button>
            ))}
          </nav>
        )}
      </div>
      {race.meeting && <Meeting race={race} onSelect={onSelect} sort={meetingSort} onSort={setMeetingSort} />}
      {!!data?.races.length && raceNo === undefined && !race.meeting && <RaceLines rows={data.races} onOpen={onSelect} />}
      {data && raceNo !== undefined && (
        <RacePane
          place={race.place}
          date={race.date}
          raceNo={raceNo}
          tab={bet}
          onTab={setBet}
          onTitles={changeTitles}
          sort={sort}
          onSort={setSort}
        />
      )}
    </>
  );
}

/** 結果かオッズがそろっていない日だけに出す */
function CollectDay({ day: d, races }: DayDetail) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  const onlyOdds = hasAllResults(d);
  const partial = races.filter((r) => r.partial).map((r) => `${r.raceNo}R`);
  if (onlyOdds && missingOdds(d) === 0) return null;
  const start = () => {
    setError(null);
    api.collectRange(d.place, d.date, d.date).then(refresh, (e) => setError(String(e)));
  };
  return (
    <div className="row">
      <button type="button" onClick={start} disabled={status?.state === "running"}>
        この日の足りない分を集める
      </button>
      <span className="muted">
        {onlyOdds
          ? `オッズが ${missingOdds(d)} レース分足りません。公式サイトにいつまで残るかは、分かっていません。`
          : "12レースの日で、最大で約50件・2〜3分です。"}
        {partial.length > 0 &&
          ` 途中の結果は ${partial.join("、")} です。そのレースだけなら、「このレースを取り直す」の4件で取り直せます。`}
      </span>
      <ErrorText>{error}</ErrorText>
    </div>
  );
}
