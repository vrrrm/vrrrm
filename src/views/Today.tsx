import { useContext } from "react";
import { api, type LiveMeeting } from "../api";
import { ErrorText, FetchButton } from "../components";
import { dayLabel, meetingName, placeName, timeLabel } from "../format";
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
    </section>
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
