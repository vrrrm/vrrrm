import { useState } from "react";
import { api, type DayDetail, type DayRow, type RaceRef } from "../api";
import { ErrorText, FetchButton } from "../components";
import { dayLabel, hasAllResults, meetingName, missingOdds, PLACES, placeName, progressLabel, requestCount } from "../format";
import { useArrows, useQuery, useShared } from "../hooks";
import RaceLines from "../RaceLines";
import RacePane from "./RacePane";

const PAGE = 100;

interface Props {
  race: RaceRef | null;
  onSelect: (race: RaceRef) => void;
}

export default function Races({ race, onSelect }: Props) {
  const { revision } = useShared();
  const [place, setPlace] = useState<number | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const { data, error } = useQuery(`${place}/${limit}`, () => api.days(place, limit), { revision, keep: true });

  const byDate = Map.groupBy(data?.days ?? [], (d) => d.date);
  return (
    <section className="split">
      <aside>
        <div className="heading">
          <h2>開催一覧</h2>
          <select
            aria-label="場"
            value={place ?? ""}
            onChange={(e) => {
              setPlace(e.target.value ? Number(e.target.value) : null);
              setLimit(PAGE);
            }}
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
        <OddsGaps place={place} race={race} onSelect={onSelect} />
        {data?.days.length === 0 && (
          <p className="muted">
            まだ開催がありません。「最近の開催の一覧を取る」か「データ収集」から集めてください。
          </p>
        )}
        {[...byDate].map(([date, days]) => (
          <div key={date}>
            <h3 className="date">{dayLabel(date, true)}</h3>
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
        {data?.hasMore && (
          <button type="button" onClick={() => setLimit(limit + PAGE)}>
            さらに古い開催を出す
          </button>
        )}
      </aside>
      <div className="content">
        {race ? (
          <DayPane race={race} onSelect={onSelect} />
        ) : (
          <p className="muted">左の一覧から開催日を選んでください。</p>
        )}
      </div>
    </section>
  );
}

/** オッズが足りない日の、はじめに出す数。集めはじめたときは、何十日もある */
const GAPS = 5;
/** 1度に集める日数。1日に送れる数を使い切ると、その日のレースも取れなくなるので、半分までにする */
const BULK = 20;

/** オッズは後から取れなくなるので、まだ集めていない日と欠けている日を、一覧の先頭にも出す */
function OddsGaps({ place, race, onSelect }: { place: number | null; race: RaceRef | null; onSelect: (race: RaceRef) => void }) {
  const { revision } = useShared();
  const [all, setAll] = useState(false);
  const { data, error } = useQuery(`gaps/${place}`, () => api.oddsGaps(place), { revision, keep: true });
  if (error) return <ErrorText>{error}</ErrorText>;
  if (!data?.length) return null;
  const more = data.length - GAPS;
  return (
    <div className="gaps">
      <h3 className="date">オッズが足りない日 {data.length} 日(古い順)</h3>
      <p className="muted">
        オッズは、開催から約1か月で公式サイトから取れなくなります。未収集の日は、開催の一覧と、集めた出走表の過去成績から見つけたものです。
      </p>
      <CollectGaps place={place} days={data.slice(0, BULK)} rest={data.length > BULK} />
      {(all ? data : data.slice(0, GAPS)).map((d) => (
        <button
          key={`${d.place}/${d.date}`}
          type="button"
          className="item"
          aria-current={(race?.place === d.place && race?.date === d.date) || undefined}
          onClick={() => onSelect({ place: d.place, date: d.date })}
        >
          <strong>{placeName(d.place)}</strong>
          <span>{dayLabel(d.date)}</span>
          <span className="tag">{d.races === 0 ? "未収集" : `オッズ ${d.odds}/${d.odds + missingOdds(d)}R`}</span>
        </button>
      ))}
      {more > 0 && (
        <button type="button" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "古い日だけにする" : `ほかの ${more} 日も出す`}
        </button>
      )}
    </div>
  );
}

/** 何件送ることになるかを、押す前に出す */
function CollectGaps({ place, days, rest }: { place: number | null; days: DayRow[]; rest: boolean }) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  const count = days.reduce((sum, d) => sum + requestCount(d), 0);
  const left = status ? Math.max(0, status.dailyLimit - status.sentToday) : count;
  const start = () => {
    setError(null);
    api.collectGaps(place, days.length).then(refresh, (e) => setError(String(e)));
  };
  return (
    <>
      <button type="button" onClick={start} disabled={status?.state === "running"}>
        {rest && "古い "}
        {days.length} 日分をまとめて集める
      </button>
      <p className="muted">
        約 {count.toLocaleString()} 件を送ります(少なくとも約 {Math.ceil((count * 2) / 60)} 分)。
        {count > left &&
          `今日送れるのは、あと ${left.toLocaleString()} 件です。残りは、日付が変わってから「データ収集」で再開できます。`}
      </p>
      <ErrorText>{error}</ErrorText>
    </>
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
      </div>
      {data?.day.title && <p className="muted">{data.day.title}</p>}
      <ErrorText>{error}</ErrorText>
      {data === null && <p>この日のデータはありません。</p>}
      {data && <CollectDay day={data.day} />}
      <div className="chips races">
        <button type="button" disabled={before === undefined} title="← キーでも移れます" onClick={() => open(before)}>
          ← 前のレース
        </button>
        {!!data?.races.length && (
          <button
            type="button"
            aria-current={raceNo === undefined || undefined}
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
      {!!data?.races.length && raceNo === undefined && <RaceLines rows={data.races} onOpen={onSelect} />}
      {data && raceNo !== undefined && (
        <RacePane place={race.place} date={race.date} raceNo={raceNo} tab={bet} onTab={setBet} />
      )}
    </>
  );
}

/** 結果かオッズがそろっていない日だけに出す */
function CollectDay({ day: d }: { day: DayRow }) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  const onlyOdds = hasAllResults(d);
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
          ? `オッズが ${missingOdds(d)} レース分足りません。公式サイトでは、開催から約1か月で取れなくなります。`
          : "12レースの日で、約50件・2分です。"}
      </span>
      <ErrorText>{error}</ErrorText>
    </div>
  );
}
