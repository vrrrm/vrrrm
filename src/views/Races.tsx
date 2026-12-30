import { useEffect, useState } from "react";
import { api, type DayDetail, type DayRow, type RaceRef } from "../api";
import { ErrorText, FetchButton } from "../components";
import { dayLabel, meetingName, PLACES, placeName } from "../format";
import { useQuery, useShared } from "../hooks";
import RacePane from "./RacePane";

const PAGE = 100;

export default function Races({ selected }: { selected: RaceRef | null }) {
  const { revision } = useShared();
  const [race, setRace] = useState(selected);
  const [place, setPlace] = useState<number | null>(null);
  const [limit, setLimit] = useState(PAGE);
  const { data, error } = useQuery(`${place}/${limit}`, () => api.days(place, limit), { revision, keep: true });

  // ほかの画面から開かれたとき
  useEffect(() => {
    if (selected) setRace(selected);
  }, [selected]);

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
                onClick={() => setRace({ place: d.place, date: d.date })}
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
          <DayPane race={race} onSelect={setRace} />
        ) : (
          <p className="muted">左の一覧から開催日を選んでください。</p>
        )}
      </div>
    </section>
  );
}

/** どこまで集めてあるか */
function progress(d: DayRow): string {
  if (d.races === 0) return "未収集";
  if (d.finalRaceNo !== null && d.results >= d.finalRaceNo) return `${d.results}R`;
  return `結果 ${d.results}/${d.finalRaceNo ?? "?"}R`;
}

function DayButton({ day: d, current, onClick }: { day: DayRow; current: boolean; onClick: () => void }) {
  return (
    <button type="button" className="item" aria-current={current || undefined} onClick={onClick}>
      <strong>{placeName(d.place)}</strong>
      <span className="muted" title={d.title ?? undefined}>
        {[d.gradeName ?? (d.title && meetingName(d.title)), d.dayNo && `${d.dayNo}日目`].filter(Boolean).join(" ")}
      </span>
      <span className="tag">{progress(d)}</span>
    </button>
  );
}

function DayPane({ race, onSelect }: { race: RaceRef; onSelect: (race: RaceRef) => void }) {
  const { revision } = useShared();
  const { data, error } = useQuery(`${race.place}/${race.date}`, () => api.day(race.place, race.date), { revision });
  const raceNo = race.raceNo ?? data?.races[0]?.raceNo;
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
      <div className="chips">
        {data?.races.map((r) => (
          <button
            key={r.raceNo}
            type="button"
            aria-current={r.raceNo === raceNo || undefined}
            title={[r.startTime, r.raceName].filter(Boolean).join(" ")}
            onClick={() => onSelect({ ...race, raceNo: r.raceNo })}
          >
            {r.raceNo}R
          </button>
        ))}
      </div>
      {data && raceNo !== undefined && (
        <RacePane key={`${race.place}/${race.date}/${raceNo}`} place={race.place} date={race.date} raceNo={raceNo} />
      )}
    </>
  );
}

/** 結果が揃っていない日だけに出す */
function CollectDay({ day: d }: { day: DayRow }) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  if (d.finalRaceNo !== null && d.results >= d.finalRaceNo) return null;
  const start = () => {
    setError(null);
    api.collectRange(d.place, d.date, d.date).then(refresh, (e) => setError(String(e)));
  };
  return (
    <div className="row">
      <button type="button" onClick={start} disabled={status?.state === "running"}>
        この日の足りない分を集める
      </button>
      <span className="muted">12レースの日で、約50件・2分です。</span>
      <ErrorText>{error}</ErrorText>
    </div>
  );
}
