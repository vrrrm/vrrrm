import { useContext, useEffect, useState } from "react";
import { api, type HistoryRow, type PlayerDetail, type PlayerRow, type StatGroup, type TrackStats } from "../api";
import { Car, ErrorText, FetchButton } from "../components";
import { dayLabel, finishLabel, personName, placeName, rate, seconds, timeLabel, trackLabel } from "../format";
import { LinksContext, useQuery, useShared } from "../hooks";
import Memo from "../Memo";
import OrderChart from "../OrderChart";
import ProfileView from "./ProfileView";

export default function Players({ selected }: { selected: string | null }) {
  const { revision, imports } = useShared();
  const [code, setCode] = useState(selected);
  const [query, setQuery] = useState("");
  const [favorites, setFavorites] = useState(false);
  const { data, error } = useQuery(`${favorites}/${query}`, () => api.players(query, favorites), {
    revision,
    keep: true,
  });

  // ほかの画面から開かれたとき
  useEffect(() => {
    if (selected) setCode(selected);
  }, [selected]);

  return (
    <section className="split">
      <aside>
        <div className="heading">
          <h2>選手</h2>
          <FetchButton jobs={["players"]} onFetch={api.fetchPlayers} title="公式サイトに1件だけ送ります">
            一覧を取る
          </FetchButton>
        </div>
        <input
          type="search"
          aria-label="選手を探す"
          placeholder="名前・カナ・コード"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <label className="check">
          <input type="checkbox" checked={favorites} onChange={(e) => setFavorites(e.target.checked)} />
          お気に入りだけ
        </label>
        <ErrorText>{error}</ErrorText>
        {data && (
          <p className="muted">
            {data.total.toLocaleString()} 人
            {data.total > data.players.length && `(先頭の ${data.players.length} 人を表示)`}
          </p>
        )}
        {data?.players.map((p) => (
          <div key={p.code} className="player">
            <button
              type="button"
              className="item"
              aria-current={p.code === code || undefined}
              onClick={() => setCode(p.code)}
            >
              <span className="muted">{p.code}</span>
              <strong>{personName(p.name)}</strong>
              <span className="muted">
                {placeName(p.homePlace)}
                {p.retired && " 引退"}
              </span>
            </button>
            <Star player={p} />
          </div>
        ))}
      </aside>
      <div className="content">
        {code ? <PlayerPane key={`${code}/${imports}`} code={code} /> : <p className="muted">左の一覧から選手を選んでください。</p>}
      </div>
    </section>
  );
}

function Star({ player: p }: { player: PlayerRow }) {
  const { touch } = useShared();
  const [error, setError] = useState<string | null>(null);
  const toggle = () => api.setFavorite(p.code, !p.favorite).then(touch, (e) => setError(String(e)));
  return (
    <>
      <button
        type="button"
        className="star"
        aria-pressed={p.favorite}
        aria-label={`${personName(p.name)}をお気に入りに入れる`}
        onClick={toggle}
      >
        {p.favorite ? "★" : "☆"}
      </button>
      <ErrorText>{error}</ErrorText>
    </>
  );
}

function PlayerPane({ code }: { code: string }) {
  const { revision } = useShared();
  const { data, error } = useQuery(code, () => api.player(code), { revision });
  if (error) return <ErrorText>{error}</ErrorText>;
  if (data === undefined) return null;
  if (data === null) return <p>この選手のデータはありません。</p>;

  const { player: p, history, profile } = data;
  const facts = [p.code, p.kana, placeName(p.homePlace), p.graduation && `${p.graduation}期`, p.retired && "引退"];
  return (
    <>
      <div className="heading">
        <h2>
          {personName(p.name)} <small>{facts.filter(Boolean).join(" / ")}</small>
        </h2>
        <Star player={p} />
      </div>
      <Memo memo={data.memo ?? ""} onSave={(text) => api.setPlayerMemo(code, text)} />
      <Stats detail={data} />
      <OrderChart rows={history.rows} />
      <h4>戦績</h4>
      {history.rows.length > 0 ? (
        <>
          <p className="muted">
            {history.total > history.rows.length
              ? `${history.total.toLocaleString()} 走のうち、新しい ${history.rows.length} 走`
              : `${history.total} 走`}
            。日付を押せるのは、レースごと集めた分です。ほかは出走表に付いていた過去成績です。
          </p>
          <HistoryTable rows={history.rows} />
        </>
      ) : (
        <p className="muted">まだ戦績がありません。</p>
      )}
      <div className="heading">
        <h3>公式のプロフィール</h3>
        <FetchButton
          jobs={[`profile/${code}`]}
          onFetch={() => api.fetchProfile(code)}
          title="公式サイトに1件だけ送ります"
        >
          {profile ? "取り直す" : "公式サイトから取る"}
        </FetchButton>
        {profile && <span className="muted">{timeLabel(profile.checkedAt)} 時点</span>}
      </div>
      {profile && <ProfileView body={profile.body} />}
    </>
  );
}

function Stats({ detail: { stats: s, byPlace, byCar, byTrack } }: { detail: PlayerDetail }) {
  if (s.runs === 0) return null;
  const facts: [string, string][] = [
    ["出走", String(s.runs)],
    ["1着", String(s.first)],
    ["2着", String(s.top2 - s.first)],
    ["3着", String(s.top3 - s.top2)],
    ["1着率", rate(s.first, s.runs)],
    ["2連対率", rate(s.top2, s.runs)],
    ["3連対率", rate(s.top3, s.runs)],
    ["事故・失格", String(s.accidents)],
    ["平均ST", seconds(s.avgStMs, 2) || "-"],
    ["平均タイム", seconds(s.avgRaceMs, 3) || "-"],
  ];
  return (
    <>
      <h4>手元のデータでの成績</h4>
      <dl className="facts">
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      <p className="muted">欠車と、不成立になったレースは数えていません。</p>
      <div className="columns">
        <Groups title="場ごと" rows={byPlace} label={placeName} />
        <Groups title="車番ごと(集めた結果だけ)" rows={byCar} label={(no) => <Car no={no} />} />
      </div>
      <Tracks rows={byTrack} />
    </>
  );
}

/** 走路状態は、発走したときのもの */
function Tracks({ rows }: { rows: TrackStats[] }) {
  return (
    <>
      <h4>走路状態ごと</h4>
      <table className="tracks">
        <thead>
          <tr>
            <th />
            <th className="num">出走</th>
            <th className="num">1着率</th>
            <th className="num">2連対率</th>
            <th className="num">3連対率</th>
            <th className="num">平均試走</th>
            <th className="num">平均タイム</th>
            <th className="num">平均ST</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((t) => (
            <tr key={t.situation}>
              <td>{trackLabel(t.situation) || (t.situation === null ? "不明" : `不明(コード ${t.situation})`)}</td>
              <td className="num">{t.runs}</td>
              <td className="num">{rate(t.first, t.runs)}</td>
              <td className="num">{rate(t.top2, t.runs)}</td>
              <td className="num">{rate(t.top3, t.runs)}</td>
              <td className="num">{seconds(t.avgTrialMs, 2) || "-"}</td>
              <td className="num">{seconds(t.avgRaceMs, 3) || "-"}</td>
              <td className="num">{seconds(t.avgStMs, 2) || "-"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="muted">
        出走表に付いてくる過去成績は、直近の走に、湿走路などの直近の走を足したものです。出走の数は、実際に走った割合とは違います。
      </p>
    </>
  );
}

interface GroupsProps {
  title: string;
  rows: StatGroup[];
  label: (key: number) => React.ReactNode;
}

function Groups({ title, rows, label }: GroupsProps) {
  if (rows.length === 0) return null;
  return (
    <div>
      <h4>{title}</h4>
      <table className="groups">
        <thead>
          <tr>
            <th />
            <th className="num">出走</th>
            <th className="num">1着率</th>
            <th className="num">2連対率</th>
            <th className="num">3連対率</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((g) => (
            <tr key={g.key}>
              <td>{label(g.key)}</td>
              <td className="num">{g.runs}</td>
              <td className="num">{rate(g.first, g.runs)}</td>
              <td className="num">{rate(g.top2, g.runs)}</td>
              <td className="num">{rate(g.top3, g.runs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function HistoryTable({ rows }: { rows: HistoryRow[] }) {
  const { openRace } = useContext(LinksContext);
  return (
    <table className="history">
      <thead>
        <tr>
          <th>日付</th>
          <th>場</th>
          <th>R</th>
          <th>着</th>
          <th>車</th>
          <th className="num">試走</th>
          <th className="num">タイム</th>
          <th className="num">ST</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={`${r.place}/${r.date}/${r.raceNo}`}>
            <td>
              {r.collected ? (
                <button
                  type="button"
                  className="link"
                  onClick={() => openRace({ place: r.place, date: r.date, raceNo: r.raceNo })}
                >
                  {dayLabel(r.date, true)}
                </button>
              ) : (
                dayLabel(r.date, true)
              )}
            </td>
            <td>{placeName(r.place)}</td>
            <td>{r.raceNo}R</td>
            <td>{finishLabel(r.finishOrder, r.accidentName)}</td>
            <td>{r.carNo !== null && <Car no={r.carNo} />}</td>
            <td className="num">{seconds(r.trialMs, 2)}</td>
            <td className="num">{seconds(r.raceMs, 3)}</td>
            <td className="num">{seconds(r.stMs, 2)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
