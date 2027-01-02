import { useContext } from "react";
import { AlertErrors, Deadline, findAlert, useAlerts } from "../alerts";
import { api, type AlertRow, type ComingRow, type DayRow, type FavoriteRun, type LiveMeeting } from "../api";
import { Car, ErrorText, FetchButton, PlayerLink } from "../components";
import { dayLabel, finishLabel, meetingName, placeName, progressLabel, timeLabel } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";
import { useNothingYet, Welcome } from "./FirstSteps";

export default function Today() {
  const { revision } = useShared();
  const { now } = useAlerts();
  const nothing = useNothingYet();
  // 発走したら次のレースに替わるように、1分ごとに読み直す
  const { data, error } = useQuery("today", api.today, { revision: `${revision}/${now.slice(0, 16)}` });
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
      <AlertErrors />
      {nothing && <Welcome />}
      {data?.meetings.length === 0 && (
        <p>{data.checkedAt ? "本日の開催はありません。" : "「公式サイトで確認」を押すと、本日の開催を取ります。"}</p>
      )}
      <div className="cards">
        {data?.meetings.map((m) => (
          <MeetingCard key={m.day.place} meeting={m} />
        ))}
      </div>
      {/* ここで選ぶと、下の表の行が増える。上に置いて、続けて押せるようにする */}
      {data?.favorites && <Favorites runs={data.favorites} today={data.date} />}
      <ChosenRaces />
      {data && data.tomorrow.length + data.next.length > 0 && <Coming tomorrow={data.tomorrow} next={data.next} />}
      {!!data?.recent.length && <Recent days={data.recent} />}
    </section>
  );
}

/** 締切前に知らせると決めたレース */
function ChosenRaces() {
  const { openRace } = useContext(LinksContext);
  const { view, now, change } = useAlerts();
  if (!view?.races.length) return null;
  const state = (r: AlertRow) => {
    if (r.notifiedAt) return `${r.notifiedAt.slice(11, 16)} に知らせました`;
    if (!r.closeAt) return "締切の時刻が分からないので、知らせられません";
    return r.closeAt > now ? `${view.minutes} 分前に知らせます` : "知らせる前に締め切りました";
  };
  return (
    <>
      <h3>締切前に知らせるレース</h3>
      <p className="muted">
        このアプリを開いている間だけ、Windows の通知で知らせます。時刻は最後に確かめたもので、当日に数分変わることがあります。近づいたら「公式サイトで確認」を押すと、次のレースの時刻が新しくなります。
      </p>
      <table className="alerts">
        <thead>
          <tr>
            <th>締切</th>
            <th>発走</th>
            <th>場</th>
            <th>R</th>
            <th>レース名</th>
            <th>知らせ</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {view.races.map((r) => (
            <tr key={`${r.place}/${r.date}/${r.raceNo}`} className={r.closeAt && r.closeAt <= now ? "absent" : undefined}>
              <td>{r.closeAt?.slice(11, 16)}</td>
              <td>{r.startAt?.slice(11, 16)}</td>
              <td>{placeName(r.place)}</td>
              <td>
                <button type="button" className="link" onClick={() => openRace({ place: r.place, date: r.date, raceNo: r.raceNo })}>
                  {r.raceNo}R
                </button>
              </td>
              <td className="muted">{r.raceName}</td>
              <td>{state(r)}</td>
              <td className="num">
                <button type="button" onClick={() => change(() => api.removeAlert(r.place, r.date, r.raceNo))}>
                  外す
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

function Favorites({ runs, today }: { runs: FavoriteRun[]; today: string }) {
  const { openRace } = useContext(LinksContext);
  const { view, now, change } = useAlerts();
  const chosen = (r: FavoriteRun) => view !== null && findAlert(view, r) !== undefined;
  const open = runs.filter((r) => !r.absent && r.closeAt !== null && r.closeAt > now);
  // 1つのレースに、お気に入りが何人も乗ることがある
  const races = [...new Map(open.map((r) => [`${r.place}/${r.date}/${r.raceNo}`, r])).values()];
  const all = races.every(chosen);
  const set = (list: FavoriteRun[], on: boolean) =>
    change(async () => {
      for (const r of list) await (on ? api.addAlert : api.removeAlert)(r.place, r.date, r.raceNo);
    });
  return (
    <>
      <div className="heading">
        <h3>お気に入りの選手が乗るレース</h3>
        {view && races.length > 1 && (
          <button type="button" className="toggle" aria-pressed={all} onClick={() => set(races, !all)}>
            {races.length} レースとも締切前に知らせる
          </button>
        )}
      </div>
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
              <th />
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
                <td>{r.hasResult ? finishLabel(r) : r.absent && "欠車"}</td>
                <td className="num">
                  {view && open.includes(r) && (
                    <button
                      type="button"
                      className="toggle"
                      aria-pressed={chosen(r)}
                      title={`締切 ${r.closeAt!.slice(11, 16)} の ${view.minutes} 分前に知らせます`}
                      onClick={() => set([r], !chosen(r))}
                    >
                      締切前に知らせる
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

/** 集めてある、昨日までの開催。今日の分を確かめる前でも、見返すものがすぐに開ける */
function Recent({ days }: { days: DayRow[] }) {
  const { openRace, openDays } = useContext(LinksContext);
  return (
    <>
      <h3>集めてある最近の開催</h3>
      <table className="recent">
        <thead>
          <tr>
            <th>日付</th>
            <th>場</th>
            <th>開催</th>
            <th>レース</th>
          </tr>
        </thead>
        <tbody>
          {days.map((d) => (
            <tr key={`${d.place}/${d.date}`}>
              <td>
                <button type="button" className="link" onClick={() => openRace({ place: d.place, date: d.date })}>
                  {dayLabel(d.date, true)}
                </button>
              </td>
              <td>{placeName(d.place)}</td>
              <td title={d.title ?? undefined}>
                {[...new Set([d.gradeName, d.title && meetingName(d.title)]), d.dayNo && `${d.dayNo}日目`]
                  .filter(Boolean)
                  .join(" / ")}
              </td>
              <td>{progressLabel(d)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p>
        <button type="button" onClick={openDays}>
          開催の一覧を開く
        </button>
      </p>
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
  const { day, next } = m;
  const title = day.title && meetingName(day.title);
  const tags = [day.gradeName, day.dayNo && `${day.dayNo}日目`, day.nighterName].filter(Boolean);
  const race = next && [
    `${next.raceNo}R`,
    next.raceName,
    next.distanceM && `${next.distanceM}m`,
    `発走 ${next.startAt.slice(11, 16)}`,
  ];
  const nothing = m.finished
    ? "最終レースの発走時刻を過ぎました。"
    : "次のレースの時刻が分かりません。「公式サイトで確認」を押すと分かることがあります。";
  return (
    <article className="card">
      <h3>
        {placeName(day.place)} <small>{tags.join(" / ")}</small>
      </h3>
      {title && title !== day.gradeName && <p title={day.title ?? undefined}>{title}</p>}
      <p>{race ? race.filter(Boolean).join(" / ") : nothing}</p>
      {next && (
        <Deadline
          place={day.place}
          date={day.date}
          raceNo={next.raceNo}
          closeAt={next.closeAt}
          checkedAt={next.checkedAt}
        />
      )}
      {m.liveStartTime && (
        <p className="muted">
          中継 {m.liveStartTime}〜{m.liveEndTime}
        </p>
      )}
      <div className="row">
        <button
          type="button"
          onClick={() =>
            openRace({ place: day.place, date: day.date, ...(next?.saved && { raceNo: next.raceNo }) })
          }
        >
          レースを見る
        </button>
        <span className="muted">
          {day.races > 0 ? `${day.races}R 分を保存済み(結果 ${day.results}R)` : "レースは未収集"}
        </span>
      </div>
    </article>
  );
}
