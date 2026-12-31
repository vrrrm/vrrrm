import { useEffect, useRef, useState } from "react";
import { api, type OddsView, type RaceDetail, type Weather } from "../api";
import { Car, ErrorText, FetchButton, PlayerLink } from "../components";
import {
  betName,
  comboLabel,
  finishLabel,
  oddsRange,
  placeName,
  seconds,
  timeLabel,
  trackLabel,
} from "../format";
import { useQuery, useShared } from "../hooks";
import LapChart from "../LapChart";
import OddsChart from "../OddsChart";
import EntryForms from "./EntryForms";
import VersusTable from "./VersusTable";

interface Props {
  place: number;
  date: string;
  raceNo: number;
}

export default function RacePane({ place, date, raceNo }: Props) {
  const { revision } = useShared();
  const key = `${place}/${date}/${raceNo}`;
  const { data: r, error } = useQuery(key, () => api.race(place, date, raceNo), { revision });
  if (error) return <ErrorText>{error}</ErrorText>;
  if (r === undefined) return null;
  if (r === null) return <p>このレースのデータはありません。</p>;

  const facts = [
    r.raceName,
    r.distanceM && `${r.distanceM}m`,
    r.startTime && `発走 ${r.startTime}`,
    r.voteCloseTime && `投票締切 ${r.voteCloseTime}`,
  ];
  const jobs = ["info", "program", "result", "odds"].map((kind) => `${kind}/${key}`);
  return (
    <>
      <div className="heading">
        <h3>
          {raceNo}R <small>{facts.filter(Boolean).join(" / ")}</small>
        </h3>
        <FetchButton
          jobs={jobs}
          onFetch={() => api.fetchRace(place, date, raceNo)}
          title="レース情報・出走表・結果・オッズを取り直します(4件)"
        >
          このレースを取り直す
        </FetchButton>
      </div>
      <WeatherLine label="発走時" weather={r.atStart} />
      <WeatherLine label="発表時" weather={r.before} />

      <h4>結果</h4>
      {r.results.length > 0 ? <Results rows={r.results} /> : <p className="muted">結果はまだありません。</p>}
      <LapChart laps={r.laps} results={r.results} />
      <div className="columns">
        {r.payouts.length > 0 && (
          <div>
            <h4>払戻金</h4>
            <Payouts rows={r.payouts} />
          </div>
        )}
        <Odds odds={r.odds} jobs={[`odds/${key}`]} onFetch={() => api.fetchOdds(place, date, raceNo)} />
      </div>
      <OddsChart history={r.oddsHistory} />
      <h4>出走表</h4>
      {r.entries.length > 0 ? <Entries rows={r.entries} /> : <p className="muted">出走表はまだありません。</p>}
      <EntryForms entries={r.entries} />
      <VersusTable entries={r.entries} versus={r.versus} />
      <Memo place={place} date={date} raceNo={raceNo} memo={r.memo ?? ""} />
    </>
  );
}

function WeatherLine({ label, weather: w }: { label: string; weather: Weather }) {
  const track = trackLabel(w.situation);
  const facts = [
    w.weather,
    track && `走路状態 ${track}`,
    w.temp !== null && `気温 ${w.temp}℃`,
    w.humid !== null && `湿度 ${w.humid}%`,
    w.roadTemp !== null && `走路温度 ${w.roadTemp}℃`,
  ].filter(Boolean);
  if (facts.length === 0) return null;
  return (
    <p className="muted weather">
      {label}: {facts.join(" / ")}
    </p>
  );
}

function Results({ rows }: { rows: RaceDetail["results"] }) {
  return (
    <table className="results">
      <thead>
        <tr>
          <th>着</th>
          <th>車</th>
          <th>選手</th>
          <th>車名</th>
          <th className="num">ハンデ</th>
          <th className="num">試走</th>
          <th className="num">タイム</th>
          <th className="num">ST</th>
          <th>備考</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.carNo} className={r.finishOrder !== null && r.finishOrder <= 3 ? "top3" : undefined}>
            <td>{r.finishOrder ?? "-"}</td>
            <td>
              <Car no={r.carNo} />
            </td>
            <td>
              <PlayerLink code={r.playerCode} name={r.playerName} />
            </td>
            <td>{r.bikeName}</td>
            <td className="num">{r.handicapM !== null && `${r.handicapM}m`}</td>
            <td className="num">{seconds(r.trialMs, 2)}</td>
            <td className="num">{seconds(r.raceMs, 3)}</td>
            <td className="num">{seconds(r.stMs, 2)}</td>
            <td>{[r.finishOrder === null && finishLabel(null, r.accidentName), r.foulCode].filter(Boolean).join(" ")}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Entries({ rows }: { rows: RaceDetail["entries"] }) {
  return (
    <table className="entries">
      <thead>
        <tr>
          <th>車</th>
          <th>選手</th>
          <th className="num">年齢</th>
          <th>ランク</th>
          <th className="num">ハンデ</th>
          <th className="num">級</th>
          <th>車名</th>
          <th className="num">期</th>
          <th>所属</th>
          <th className="num">試走</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((e) => (
          <tr key={e.carNo} className={e.absent ? "absent" : undefined}>
            <td>
              <Car no={e.carNo} />
            </td>
            <td>
              <PlayerLink code={e.playerCode} name={e.playerName} />
              {e.absent && " (欠車)"}
              {!!e.form?.otherRaces.length && (
                <small className="muted"> {e.form.otherRaces.map((n) => `${n}R`).join("・")}にも出走</small>
              )}
            </td>
            <td className="num">{e.age}</td>
            <td>{e.rank}</td>
            <td className="num">{e.handicapM !== null && `${e.handicapM}m`}</td>
            <td className="num">{e.bikeClass}</td>
            <td>{e.bikeName}</td>
            <td className="num">{e.graduation}</td>
            <td>{placeName(e.homePlace)}</td>
            <td className="num">{seconds(e.trialMs, 2)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Payouts({ rows }: { rows: RaceDetail["payouts"] }) {
  return (
    <table className="payouts">
      <thead>
        <tr>
          <th>賭式</th>
          <th>買い目</th>
          <th className="num">払戻</th>
          <th className="num">人気</th>
          <th className="num">票数</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((p, i) => (
          <tr key={i}>
            <td>
              {rows[i - 1]?.betType !== p.betType && betName(p.betType)}
              {/* 特払いや返還など、ふだんと違うときだけ出す */}
              {p.typeName && p.typeName !== "通常" && ` (${p.typeName})`}
            </td>
            <td>{p.combo ? comboLabel(p.betType, p.combo.split("-")) : "-"}</td>
            <td className="num">{p.refundYen !== null ? `${p.refundYen.toLocaleString()}円` : "-"}</td>
            <td className="num">{p.popularity ?? "-"}</td>
            <td className="num">{p.votes?.toLocaleString() ?? "-"}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Odds({ odds, jobs, onFetch }: { odds: OddsView | null; jobs: string[]; onFetch: () => Promise<void> }) {
  const [tab, setTab] = useState("tns");
  const bet = odds?.bets.find((b) => b.betType === tab) ?? odds?.bets[0];
  return (
    <div>
      <div className="heading">
        <h4>オッズ</h4>
        <FetchButton jobs={jobs} onFetch={onFetch} title="このレースのオッズだけを取り直します(1件)">
          オッズを取り直す
        </FetchButton>
        {odds && <span className="muted">{timeLabel(odds.checkedAt)} 時点</span>}
      </div>
      {!bet && <p className="muted">保存したオッズはありません。公式サイトでは、約1か月で取れなくなります。</p>}
      {odds && bet && (
        <>
          <div className="chips">
            {odds.bets.map((b) => (
              <button
                key={b.betType}
                type="button"
                aria-current={b === bet || undefined}
                onClick={() => setTab(b.betType)}
              >
                {betName(b.betType)}
              </button>
            ))}
          </div>
          <div className="scroll">
            <table className="odds">
              <thead>
                <tr>
                  <th className="num">人気</th>
                  <th>買い目</th>
                  <th className="num">オッズ</th>
                </tr>
              </thead>
              <tbody>
                {bet.odds.map((o, i) => (
                  <tr key={o.cars.join("-")}>
                    <td className="num">{o.low === null ? "-" : i + 1}</td>
                    <td>{comboLabel(bet.betType, o.cars)}</td>
                    <td className="num">{oddsRange(o.low, o.high)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {bet.votes !== null && <p className="muted">売れた票数: {bet.votes.toLocaleString()}</p>}
        </>
      )}
    </div>
  );
}

/** 入力が止まるか、欄の外を押すと保存する */
function Memo({ place, date, raceNo, memo }: Props & { memo: string }) {
  const [text, setText] = useState(memo);
  const [saved, setSaved] = useState(memo);
  const [error, setError] = useState<string | null>(null);
  // 前の保存が終わってから次を送り、古い内容で上書きしない
  const last = useRef<Promise<void>>(Promise.resolve());

  const save = () => {
    if (text === saved) return;
    last.current = last.current
      .then(() => api.setMemo(place, date, raceNo, text))
      .then(
        () => {
          setSaved(text);
          setError(null);
        },
        (e) => setError(`メモを保存できませんでした。${e}`),
      );
  };
  useEffect(() => {
    const timer = setTimeout(save, 800);
    return () => clearTimeout(timer);
  }, [text]);

  return (
    <>
      <h4>
        <label htmlFor="memo">メモ</label>
      </h4>
      <textarea id="memo" rows={3} value={text} onChange={(e) => setText(e.target.value)} onBlur={save} />
      <p className="muted">{text !== saved ? "入力中" : saved !== "" ? "保存しました" : "入力すると自動で保存します"}</p>
      <ErrorText>{error}</ErrorText>
    </>
  );
}
