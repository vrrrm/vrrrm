import { useContext, useState } from "react";
import {
  api,
  type HistoryRow,
  type PlayerDetail,
  type PlayerRow,
  type StatGroup,
} from "../api";
import { Car, Choice, CollectButton, ErrorText, FetchButton } from "../components";
import {
  dayLabel,
  finishLabel,
  numberOf,
  personName,
  PLACES,
  placeName,
  rate,
  seconds,
  timeLabel,
  trackLabel,
} from "../format";
import { LinksContext, type PlayerRef, useQuery, useShared } from "../hooks";
import Memo from "../Memo";
import RunChart, { type RunValue } from "../RunChart";
import Compare from "./Compare";
import ProfileView from "./ProfileView";
import { BLANK, FilterForm, isFiltered, Pace, runFilter, statFacts, Tracks } from "./runs";

interface Props {
  player: PlayerRef | null;
  onSelect: (player: PlayerRef) => void;
}

export default function Players({ player, onSelect }: Props) {
  const { revision, imports } = useShared();
  const { code, rival } = player ?? {};
  /** 比べる相手を一覧から選んでいるところなら、その選手 */
  const [chooser, setChooser] = useState<string>();
  const choosing = code !== undefined && chooser === code && !rival;
  const [query, setQuery] = useState("");
  const [favorites, setFavorites] = useState(false);
  const [home, setHome] = useState("");
  const [rank, setRank] = useState("");
  /** 推移のグラフに出すもの。選手を替えても、同じものを見比べられるようにする */
  const [chart, setChart] = useState<RunValue>("order");
  const { data, error } = useQuery(
    [favorites, home, rank, query].join("/"),
    // 次の一覧が届くまで前の一覧を出しておくので、並び順も一覧と一緒に覚える
    async () => ({ ...(await api.players({ query, favorites, homePlace: numberOf(home), rank })), ranked: rank !== "" }),
    { revision, keep: true },
  );

  const choose = (next: string) => {
    if (code === undefined || (!choosing && !rival)) return onSelect({ code: next });
    if (next === code) return;
    onSelect({ code, rival: next });
    setChooser(undefined);
  };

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
        <div className="row">
          <Choice
            label=""
            aria-label="所属"
            none="全場の所属"
            options={PLACES}
            value={home}
            onChange={(e) => setHome(e.target.value)}
          />
          <Choice
            label=""
            aria-label="ランク"
            none="全ランク"
            options={["S", "A", "B"].map((r) => [r, `${r} ランク`] as const)}
            value={rank}
            onChange={(e) => setRank(e.target.value)}
          />
        </div>
        <label className="check">
          <input type="checkbox" checked={favorites} onChange={(e) => setFavorites(e.target.checked)} />
          お気に入りだけ
        </label>
        <ErrorText>{error}</ErrorText>
        {data && (
          <p className="muted">
            {data.total.toLocaleString()} 人
            {data.total > data.players.length && `(先頭の ${data.players.length} 人を表示)`}
            {data.ranked && "。集めた中で最も新しい出走表のランクの順です"}
          </p>
        )}
        {data?.players.map((p) => (
          <div key={p.code} className="player">
            <button
              type="button"
              className="item"
              aria-current={p.code === code || p.code === rival || undefined}
              onClick={() => choose(p.code)}
            >
              {/* 左端は、並び順の元。両方を出すと、名前が入りきらない */}
              <span className="muted">{data.ranked ? p.rank : p.code}</span>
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
        {choosing && (
          <p role="status">
            <strong>左の一覧から、比べる相手を選んでください。</strong>{" "}
            <button type="button" onClick={() => setChooser(undefined)}>
              やめる
            </button>
          </p>
        )}
        {!code ? (
          <p className="muted">左の一覧から選手を選んでください。</p>
        ) : rival ? (
          <Compare codes={[code, rival]} onEnd={() => onSelect({ code })} />
        ) : (
          <PlayerPane
            key={`${code}/${imports}`}
            code={code}
            chart={chart}
            onChart={setChart}
            onCompare={() => setChooser(code)}
          />
        )}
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

/** 良走路のコード */
const GOOD = 0;
/** 戦績から1度に集めるレースの数 */
const BULK = 30;
/** 1レースに送る件数。レース情報、出走表、結果、オッズ */
const PER_RACE = 4;
/** グラフに出す走の数。これより多いと、点が重なって読めない */
const CHART = 50;

interface PaneProps {
  code: string;
  chart: RunValue;
  onChart: (value: RunValue) => void;
  onCompare: () => void;
}

function PlayerPane({ code, chart, onChart, onCompare }: PaneProps) {
  const { revision } = useShared();
  const [filter, setFilter] = useState(BLANK);
  const [all, setAll] = useState(false);
  const { data, error } = useQuery(
    JSON.stringify([code, filter, all]),
    () => api.player(code, runFilter(filter), all),
    { revision, keep: true },
  );
  if (error) return <ErrorText>{error}</ErrorText>;
  if (data === undefined) return null;
  if (data === null) return <p>この選手のデータはありません。</p>;

  const { player: p, history, profile } = data;
  const filtered = isFiltered(filter);
  const facts = [p.code, p.kana, placeName(p.homePlace), p.graduation && `${p.graduation}期`, p.retired && "引退"];
  return (
    <>
      <div className="heading">
        <h2>
          {personName(p.name)} <small>{facts.filter(Boolean).join(" / ")}</small>
        </h2>
        <Star player={p} />
        <button type="button" onClick={onCompare}>
          ほかの選手と比べる
        </button>
      </div>
      <Memo memo={data.memo ?? ""} onSave={(text) => api.setPlayerMemo(code, text)} />
      {(filtered || history.total > 0) && (
        <FilterForm title="成績と戦績を絞る" filter={filter} onChange={setFilter} handicaps={data.handicaps} />
      )}
      <Stats detail={data} />
      <RunChart
        rows={history.rows.slice(0, CHART)}
        value={chart}
        onValue={onChart}
        track={numberOf(filter.track) ?? GOOD}
      />
      <h4>戦績</h4>
      {history.rows.length > 0 ? (
        <>
          <p className="muted">
            {history.total > history.rows.length
              ? `${history.total.toLocaleString()} 走のうち、新しい ${history.rows.length} 走`
              : `${history.total} 走`}
            。日付を押せるのは、レースごと集めた分です。ほかは出走表に付いていた過去成績です。
          </p>
          {data.uncollected > 0 && (
            <CollectButton
              count={Math.min(data.uncollected, BULK) * PER_RACE}
              onCollect={() => api.collectPlayer(code, runFilter(filter), BULK)}
              note="集めた走は、車番・ハンデごとの成績とレース運びにも入ります。その前の過去成績も一緒に届くので、もっと古い走が増えることがあります。"
            >
              {data.uncollected > BULK
                ? `まだ集めていない ${data.uncollected} レースのうち、新しい ${BULK} レースを集める`
                : `まだ集めていない ${data.uncollected} レースを集める`}
            </CollectButton>
          )}
          <HistoryTable rows={history.rows} />
          {history.total > history.rows.length && (
            <p>
              <button type="button" onClick={() => setAll(true)}>
                残りの {(history.total - history.rows.length).toLocaleString()} 走も出す
              </button>
            </p>
          )}
        </>
      ) : (
        <p className="muted">{filtered ? "この条件に合う走はありません。" : "まだ戦績がありません。"}</p>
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

function Stats({ detail: { stats: s, byPlace, byCar, byTrack, pace } }: { detail: PlayerDetail }) {
  if (s.runs === 0) return null;
  return (
    <>
      <h4>手元のデータでの成績</h4>
      <dl className="facts">
        {statFacts(s).map(([label, value]) => (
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
      <Tracks sides={[{ rows: byTrack }]} />
      <Pace sides={[{ rows: pace }]} />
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
          <th className="num">ハンデ</th>
          <th>走路</th>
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
            <td className="num">{r.handicapM !== null && `${r.handicapM}m`}</td>
            <td>{trackLabel(r.situation)}</td>
            <td className="num">{seconds(r.trialMs, 2)}</td>
            <td className="num">{seconds(r.raceMs, 3)}</td>
            <td className="num">{seconds(r.stMs, 2)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
