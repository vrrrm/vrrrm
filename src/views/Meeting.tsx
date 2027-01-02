import { api, type MeetingDay, type MeetingRider, type RaceRef } from "../api";
import { ErrorText, PlayerLink, SortHead, type SortProps, Star } from "../components";
import { dayLabel, finishLabel, hasAllResults, placeName } from "../format";
import { useQuery, useShared } from "../hooks";
import { rankValue, type SortColumn, sortRows } from "../sort";

const COLUMNS = new Map<string, SortColumn<MeetingRider>>([
  ["ランク", { value: (r) => rankValue(r.rank) }],
  ["所属", { value: (r) => r.homePlace }],
]);

interface Props extends SortProps {
  race: RaceRef;
  onSelect: (race: RaceRef) => void;
}

/** 節のまとめ。選手ごとに、初日から最終日までの着順を並べる */
export default function Meeting({ race: { place, date }, onSelect, ...sort }: Props) {
  const { revision } = useShared();
  const { data, error } = useQuery(`${place}/${date}`, () => api.meeting(place, date), { revision });
  if (error) return <ErrorText>{error}</ErrorText>;
  if (!data) return null;
  const { days, riders } = data;
  if (riders.length === 0) return <p>この節の結果は、まだありません。</p>;
  const lacking = days.filter(({ day }) => !hasAllResults(day)).map(({ day }) => dayLabel(day.date));
  return (
    <>
      <h3>
        節のまとめ{" "}
        <small>
          {dayLabel(days[0]!.day.date)}〜{dayLabel(days.at(-1)!.day.date)} / {riders.length} 人
          {sort.sort && ` / ${sort.sort.key}の${sort.sort.reversed ? "逆" : ""}順`}
        </small>
      </h3>
      <p className="muted">
        はじめは、最後に走ったレースの新しい順で、同じレースなら着順です。着順を押すと、そのレースを開きます。ランクと所属は、見出しを押すと並べ替えます。
        {lacking.length > 0 &&
          ` ${lacking.join("、")} は、結果がそろっていません。ほかの出走表に付いていた過去成績で補っていますが、載っていない走もあります。`}
      </p>
      <table className="meeting">
        <thead>
          <tr>
            <th>選手</th>
            <SortHead {...sort} id="ランク">
              ランク
            </SortHead>
            <SortHead {...sort} id="所属">
              所属
            </SortHead>
            {days.map(({ day }) => (
              <th key={day.date}>
                <button type="button" className="link" onClick={() => onSelect({ place, date: day.date })}>
                  {dayLabel(day.date)}
                </button>
                {day.dayNo !== null && <small> {day.dayNo}日目</small>}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {sortRows(riders, sort.sort, COLUMNS).map((r) => (
            <tr key={r.code}>
              <td>
                <Star code={r.code} name={r.name} favorite={r.favorite} />
                <PlayerLink code={r.code} name={r.name} />
              </td>
              <td>{r.rank}</td>
              <td>{placeName(r.homePlace)}</td>
              {days.map((d) => (
                <td key={d.day.date}>
                  <Runs day={d} runs={r.runs} onOpen={(raceNo) => onSelect({ place, date: d.day.date, raceNo })} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** 1日分の走。1日に2回走ることもある */
function Runs({ day, runs, onOpen }: { day: MeetingDay; runs: MeetingRider["runs"]; onOpen: (raceNo: number) => void }) {
  const today = runs.filter((run) => run.date === day.day.date);
  if (today.length === 0) return <span className="muted">-</span>;
  return today.map((run) => {
    const label = finishLabel(run);
    return (
      <span key={run.raceNo} className="run">
        {day.races.includes(run.raceNo) ? (
          <button type="button" className="link" onClick={() => onOpen(run.raceNo)}>
            {label}
          </button>
        ) : (
          label
        )}{" "}
        <small>{run.raceNo}R</small>
      </span>
    );
  });
}
