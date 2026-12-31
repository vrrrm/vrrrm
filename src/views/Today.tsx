import { useContext } from "react";
import { api, type ComingRow, type FavoriteRun, type LiveMeeting } from "../api";
import { Car, ErrorText, FetchButton, PlayerLink } from "../components";
import { dayLabel, finishLabel, meetingName, placeName, timeLabel } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";

export default function Today() {
  const { revision } = useShared();
  const { data, error } = useQuery("today", api.today, { revision });
  return (
    <section>
      <div className="heading">
        <h2>本日の開催{data && <small> {dayLabel(data.date, true)}</small>}</h2>
        <FetchButton jobs={["hold/today"]} onFetch={api.fetchToday} title="公式サイトに1件だけ送ります">
          公式サイトで確認
        </FetchButton>
        <span className="muted">
          {data?.checkedAt ? `${timeLabel(data.checkedAt)} に確認` : "今日はまだ確認していません"}
        </span>
      </div>
      <ErrorText>{error}</ErrorText>
      {data?.meetings.length === 0 && (
        <p>{data.checkedAt ? "本日の開催はありません。" : "「公式サイトで確認」を押すと、本日の開催を取ります。"}</p>
      )}
      <div className="cards">
        {data?.meetings.map((m) => (
          <MeetingCard key={m.day.place} meeting={m} />
        ))}
      </div>
      {data?.favorites && <Favorites runs={data.favorites} today={data.date} />}
      {data && data.tomorrow.length + data.next.length > 0 && <Coming tomorrow={data.tomorrow} next={data.next} />}
    </section>
  );
}

function Favorites({ runs, today }: { runs: FavoriteRun[]; today: string }) {
  const { openRace } = useContext(LinksContext);
  return (
    <>
      <h3>お気に入りの選手が乗るレース</h3>
      {runs.length === 0 ? (
        <p className="muted">
          手元にある今日と明日の出走表には、いません。出走表は「データ収集」の「本日の開催」などで集められます。
        </p>
      ) : (
        <table className="favorites">
          <thead>
            <tr>
              <th>日</th>
              <th>発走</th>
              <th>場</th>
              <th>R</th>
              <th>レース名</th>
              <th>車</th>
              <th>選手</th>
              <th className="num">ハンデ</th>
              <th>着</th>
            </tr>
          </thead>
          <tbody>
            {runs.map((r) => (
              <tr key={`${r.place}/${r.date}/${r.raceNo}/${r.carNo}`} className={r.absent ? "absent" : undefined}>
                <td>{r.date === today ? "今日" : "明日"}</td>
                <td>{r.startTime}</td>
                <td>{placeName(r.place)}</td>
                <td>
                  <button
                    type="button"
                    className="link"
                    onClick={() => openRace({ place: r.place, date: r.date, raceNo: r.raceNo })}
                  >
                    {r.raceNo}R
                  </button>
                </td>
                <td className="muted">{r.raceName}</td>
                <td>
                  <Car no={r.carNo} />
                </td>
                <td>
                  <PlayerLink code={r.playerCode} name={r.playerName} />
                </td>
                <td className="num">{r.handicapM !== null && `${r.handicapM}m`}</td>
                <td>{r.hasResult ? finishLabel(r.finishOrder, r.accidentName) : r.absent && "欠車"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

/** 各場の、これからの開催。取った「本日の開催」に入っていたもの */
function Coming({ tomorrow, next }: { tomorrow: ComingRow[]; next: ComingRow[] }) {
  const period = (m: ComingRow) => [m.periodStart, m.periodEnd].filter((d) => d !== null).map((d) => dayLabel(d)).join("〜");
  const row = (when: string, m: ComingRow) => {
    const title = m.title && meetingName(m.title);
    return (
      <tr key={`${m.place}/${m.periodStart}`}>
        <td>{when}</td>
        <td>{placeName(m.place)}</td>
        <td>{period(m)}</td>
        <td>{[...new Set([m.gradeName, title])].filter(Boolean).join(" / ")}</td>
        <td>{m.liveStartTime && `${m.liveStartTime}〜${m.liveEndTime ?? ""}`}</td>
      </tr>
    );
  };
  return (
    <>
      <h3>これからの開催</h3>
      <table className="coming">
        <thead>
          <tr>
            <th />
            <th>場</th>
            <th>期間</th>
            <th>開催</th>
            <th>中継</th>
          </tr>
        </thead>
        <tbody>
          {tomorrow.map((m) => row(m.dayNo ? `明日(${m.dayNo}日目)` : "明日", m))}
          {next.map((m) => row("次の開催", m))}
        </tbody>
      </table>
    </>
  );
}

function MeetingCard({ meeting: m }: { meeting: LiveMeeting }) {
  const { openRace } = useContext(LinksContext);
  const { day } = m;
  const start = m.raceStartTime ?? day.firstStart;
  const tags = [day.gradeName, day.dayNo && `${day.dayNo}日目`, day.nighterName].filter(Boolean);
  const race = [m.raceNo && `${m.raceNo}R`, m.raceName, m.distanceM && `${m.distanceM}m`, start && `発走 ${start}`].filter(Boolean);
  return (
    <article className="card">
      <h3>
        {placeName(day.place)} <small>{tags.join(" / ")}</small>
      </h3>
      {day.title && <p title={day.title}>{meetingName(day.title)}</p>}
      <p className="muted">
        {race.join(" / ")}
        {m.liveStartTime && (
          <>
            <br />
            中継 {m.liveStartTime}〜{m.liveEndTime}
          </>
        )}
      </p>
      <div className="row">
        <button type="button" onClick={() => openRace({ place: day.place, date: day.date })}>
          レースを見る
        </button>
        <span className="muted">
          {day.races > 0 ? `${day.races}R 分を保存済み(結果 ${day.results}R)` : "レースは未収集"}
        </span>
      </div>
    </article>
  );
}
