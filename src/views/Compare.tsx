import { useContext, useState } from "react";
import { api, type Comparison, type HistoryRow } from "../api";
import { ErrorText, PlayerLink } from "../components";
import { dayLabel, finishLabel, personName, placeName, seconds, trackLabel } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";
import { BLANK, FilterForm, isFiltered, Pace, runFilter, statFacts, Tracks } from "./runs";

interface Props {
  codes: [string, string];
  onEnd: () => void;
}

/** 2人を同じ条件で絞って、並べる。どちらが良いかは、ここでは決めない */
export default function Compare({ codes, onEnd }: Props) {
  const { revision } = useShared();
  const [filter, setFilter] = useState(BLANK);
  const { data, error } = useQuery(JSON.stringify([codes, filter]), () => api.compare(codes, runFilter(filter)), {
    revision,
    keep: true,
  });
  if (error) return <ErrorText>{error}</ErrorText>;
  if (data === undefined) return null;
  if (data === null) return <p>この選手のデータはありません。</p>;

  const [a, b] = data.sides;
  const names = data.sides.map((s) => personName(s.player.name));
  const facts = data.sides.map((s) => statFacts(s.stats));
  return (
    <>
      <div className="heading">
        <h2>
          {names[0]} と {names[1]}
        </h2>
        <button type="button" onClick={onEnd}>
          比べるのをやめる
        </button>
      </div>
      <p className="muted">左の一覧で選ぶと、{names[1]} と入れ替わります。</p>
      <FilterForm title="2人を同じ条件で絞る" filter={filter} onChange={setFilter} handicaps={data.handicaps} />

      <h4>手元のデータでの成績</h4>
      <table className="compare">
        <thead>
          <tr>
            <th />
            {data.sides.map(({ player: p }) => (
              <th key={p.code} className="num">
                <PlayerLink code={p.code} name={p.name} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {facts[0]?.map(([label, value], i) => (
            <tr key={label}>
              <td>{label}</td>
              <td className="num">{value}</td>
              <td className="num">{facts[1]?.[i]?.[1]}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="muted">欠車と、不成立になったレースは数えていません。</p>

      <Met data={data} names={names} filtered={isFiltered(filter)} />
      <Tracks sides={[a, b].map((s, i) => ({ name: names[i], rows: s.byTrack }))} />
      <Pace sides={[a, b].map((s, i) => ({ name: names[i], rows: s.pace }))} />
    </>
  );
}

/** 2人が乗った同じレース。回数が少ないので、率にはしない */
function Met({ data: { met, ahead, tied }, names, filtered }: { data: Comparison; names: string[]; filtered: boolean }) {
  const { openRace } = useContext(LinksContext);
  const finished = ahead[0] + ahead[1] + tied;
  const run = (r: HistoryRow) => (
    <>
      <td>{finishLabel(r.finishOrder, r.accidentName)}</td>
      <td className="num">{r.handicapM !== null && `${r.handicapM}m`}</td>
      <td className="num">{seconds(r.trialMs, 2)}</td>
      <td className="num">{seconds(r.raceMs, 3)}</td>
    </>
  );
  return (
    <>
      <h4>同じレースに乗ったとき</h4>
      {met.length === 0 ? (
        <p className="muted">
          {filtered ? "この条件に合う、同じレースはありません。" : "同じレースに乗った記録は、手元のデータにはありません。"}
        </p>
      ) : (
        <>
          <p>
            {met.length} 走のうち、2人とも完走したのは {finished} 走です。先着は {names[0]} が {ahead[0]} 回、{names[1]} が{" "}
            {ahead[1]} 回{tied > 0 && `、同着が ${tied} 回`}です。
          </p>
          <table className="met grouped">
            <thead>
              <tr>
                <th rowSpan={2}>日付</th>
                <th rowSpan={2}>場</th>
                <th rowSpan={2}>R</th>
                <th rowSpan={2}>走路</th>
                {names.map((name, i) => (
                  <th key={i} colSpan={4}>
                    {name}
                  </th>
                ))}
              </tr>
              <tr>
                {names.flatMap((_, i) => [
                  <th key={`${i}着`} className="first">
                    着
                  </th>,
                  ...["ハンデ", "試走", "タイム"].map((label) => (
                    <th key={`${i}${label}`} className="num">
                      {label}
                    </th>
                  )),
                ])}
              </tr>
            </thead>
            <tbody>
              {met.map(([a, b]) => (
                <tr key={`${a.place}/${a.date}/${a.raceNo}`}>
                  <td>
                    {a.collected || b.collected ? (
                      <button
                        type="button"
                        className="link"
                        onClick={() => openRace({ place: a.place, date: a.date, raceNo: a.raceNo })}
                      >
                        {dayLabel(a.date, true)}
                      </button>
                    ) : (
                      dayLabel(a.date, true)
                    )}
                  </td>
                  <td>{placeName(a.place)}</td>
                  <td>{a.raceNo}R</td>
                  <td>{trackLabel(a.situation)}</td>
                  {run(a)}
                  {run(b)}
                </tr>
              ))}
            </tbody>
          </table>
          <p className="muted">
            手元にあるのは、集めた結果と、出走表に付いてくる過去成績だけなので、実際にはもっと同じレースに乗っていることがあります。
          </p>
        </>
      )}
    </>
  );
}
