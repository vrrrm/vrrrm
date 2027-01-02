import { Fragment, useLayoutEffect, useRef, useState } from "react";
import { AlertErrors, Deadline, useAlerts } from "../alerts";
import { api, type OddsHistory, type OddsView, type RaceDetail, type Weather } from "../api";
import { Car, ErrorText, FetchButton, PlayerLink, SortHead, type SortProps, Star } from "../components";
import {
  betName,
  comboLabel,
  dayLabel,
  finishLabel,
  oddsRange,
  payoutLabel,
  placeName,
  raceNotes,
  seconds,
  timeLabel,
  trackLabel,
} from "../format";
import { useQuery, useShared } from "../hooks";
import LapChart from "../LapChart";
import Memo from "../Memo";
import OddsChart, { comboKey } from "../OddsChart";
import EntryForms from "./EntryForms";
import { sortEntries } from "./entryOrder";
import { SortedTitle } from "./SortedTitle";
import VersusTable from "./VersusTable";

/** 推移に出す買い目の、初めの数と、選べる数 */
const SHOWN = 5;
const MAX_SHOWN = 8;

interface Props {
  place: number;
  date: string;
  raceNo: number;
}

interface BetProps {
  /** 選んだ賭式。レースを移っても残す */
  tab: string;
  onTab: (bet: string) => void;
}

interface TitleProps {
  /** 中の見出しを、上から順に伝える */
  onTitles: (titles: string[]) => void;
}

interface Shown {
  odds: OddsView["bets"][number] | undefined;
  bet: string;
  history?: OddsHistory;
  /** 推移を読めなかった理由 */
  historyError?: string;
}

/** 選んだ賭式のオッズと、その推移。選んだ賭式のオッズがないレースでは、ある賭式を出す */
async function loadOdds({ place, date, raceNo }: Props, detail: RaceDetail, tab: string): Promise<Shown> {
  const odds = detail.odds?.bets.find((b) => b.betType === tab) ?? detail.odds?.bets[0];
  const bet = odds?.betType ?? "tns";
  // 単勝はレースと一緒に届く。ほかの賭式は、保存した応答をすべて読む
  if (bet === "tns") return { odds, bet, history: detail.oddsHistory };
  try {
    return { odds, bet, history: await api.oddsHistory(place, date, raceNo, bet) };
  } catch (e) {
    return { odds, bet, historyError: String(e) };
  }
}

/** `sort` は、選んだ賭式と同じく、レースを移っても残す */
export default function RacePane({ tab, onTab, onTitles, sort, onSort, ...race }: Props & BetProps & TitleProps & SortProps) {
  const { revision, imports } = useShared();
  const wanted = `${race.place}/${race.date}/${race.raceNo}`;
  // 移った先が読めるまでは、前のレースを出しておく。推移のグラフは、後から出ると下がずれるので、一緒に読む
  const { data, error } = useQuery(
    `${wanted}/${tab}`,
    async () => {
      const detail = await api.race(race.place, race.date, race.raceNo);
      return detail && { race, imports, detail, shown: await loadOdds(race, detail, tab) };
    },
    { revision, keep: true },
  );
  // レースを移るか、メモを取り込んだら、読んだ内容で開き直す
  const id = data && [...Object.values(data.race), data.imports].join("/");
  const box = useRef<HTMLDivElement>(null);
  const seen = useRef<Seen>(null);
  useLayoutEffect(() => {
    seen.current = findSeen(box.current);
  }, [wanted]);
  useLayoutEffect(() => {
    if (box.current && seen.current) keepSeen(box.current, seen.current);
    seen.current = null;
  }, [id]);
  // 中身のない部分は見出しも出ないので、出ているものから拾う
  useLayoutEffect(() => onTitles(titlesIn(box.current).map((title) => title.textContent)), [data, onTitles]);
  if (error) return <ErrorText>{error}</ErrorText>;
  if (data === undefined) return null;
  if (data === null) return <p>このレースのデータはありません。</p>;
  return (
    <div className="race" ref={box}>
      <Race key={id} {...data.race} detail={data.detail} {...data.shown} onTab={onTab} sort={sort} onSort={onSort} />
    </div>
  );
}

/** 見ている部分の見出しと、画面の中での高さ */
interface Seen {
  title: string | null;
  top: number;
}

const titlesIn = (box: Element | null | undefined) => [...(box?.querySelectorAll<HTMLElement>("h4, figcaption") ?? [])];

/** レースの並びのすぐ下にある部分。見出しがまだ下にあれば `null` */
function findSeen(box: HTMLElement | null): Seen | null {
  const content = box?.closest(".content");
  const bottom = content?.querySelector(".bar")?.getBoundingClientRect().bottom ?? 0;
  // 固定していない並びは、画面の外まで動いている
  const edge = Math.max(bottom, content?.getBoundingClientRect().top ?? 0) + 40;
  const last = titlesIn(box).findLast((title) => title.getBoundingClientRect().top <= edge);
  return last ? { title: last.textContent, top: last.getBoundingClientRect().top } : null;
}

/** 表の長さはレースごとに違うので、同じ見出しを同じ高さに戻す。なければ動かさない */
function keepSeen(box: HTMLElement, { title, top }: Seen) {
  const same = titlesIn(box).find((e) => e.textContent === title);
  if (same) box.closest(".content")?.scrollBy(0, same.getBoundingClientRect().top - top);
}

/** 見出しを、中身のいちばん上か、上に固定してある `bar` のすぐ下に出す */
export function toTitle(bar: HTMLElement | null, title: string) {
  const content = bar?.closest(".content");
  const target = titlesIn(content?.querySelector(".race")).find((e) => e.textContent === title);
  if (!bar || !content || !target) return;
  const covered = getComputedStyle(bar).position === "sticky" ? bar.offsetHeight : 0;
  const top = content.getBoundingClientRect().top + covered + 8;
  content.scrollBy(0, target.getBoundingClientRect().top - top);
  // 続けて Tab キーを押すと、移った先の中のボタンへ進むようにする
  target.tabIndex = -1;
  target.focus({ preventScroll: true });
}

interface RaceProps extends Props, Shown, SortProps, Pick<BetProps, "onTab"> {
  detail: RaceDetail;
}

function Race({ place, date, raceNo, detail: r, odds, bet, history, historyError, onTab, ...sort }: RaceProps) {
  const key = `${place}/${date}/${raceNo}`;
  /** 賭式ごとに、推移に出すと選んだ買い目。なければ人気の上位 */
  const [picked, setPicked] = useState<Record<string, string[]>>({});

  const facts = [
    r.raceName,
    r.distanceM && `${r.distanceM}m`,
    r.startTime && `発走 ${r.startTime}`,
    r.voteCloseTime && `投票締切 ${r.voteCloseTime}`,
  ];
  const ranking = (odds?.odds ?? []).filter((o) => o.low !== null).map((o) => comboKey(o.cars));
  // 1台ずつの賭式は、票のない車も含めてすべて出せる
  const few = (odds?.odds.length ?? 0) <= MAX_SHOWN;
  const shown = few
    ? (odds?.odds ?? []).map((o) => comboKey(o.cars))
    : (picked[bet] ?? ranking.slice(0, SHOWN));
  const entries = sortEntries(r.entries, sort.sort);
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
        {r.results.length > 0 && <OfficialPage place={place} date={date} raceNo={raceNo} />}
      </div>
      <RaceDeadline place={place} date={date} raceNo={raceNo} time={r.voteCloseTime} checkedAt={r.timesCheckedAt} />
      <WeatherLine race={r} date={date} />

      <h4>結果</h4>
      {r.partial && (
        <p role="status">
          途中の結果です。上位の車だけで、タイムなどが入っていないことがあります。残りが出ていれば、「このレースを取り直す」で入ります。
        </p>
      )}
      {r.voided && (
        <p role="status">
          このレースは不成立です。着順と払戻金はなく、投票は返還になりました。成績にも数えません。
        </p>
      )}
      {r.results.length > 0 ? <Results rows={r.results} voided={r.voided} /> : <p className="muted">結果はまだありません。</p>}
      <LapChart laps={r.laps} results={r.results} />
      <div className="columns">
        {r.payouts.length > 0 && (
          <div>
            <h4>払戻金</h4>
            <Payouts rows={r.payouts} />
          </div>
        )}
        <Odds
          odds={r.odds}
          bet={odds}
          onTab={onTab}
          jobs={[`odds/${key}`]}
          onFetch={() => api.fetchOdds(place, date, raceNo)}
          voided={r.voided}
          shown={few ? null : shown}
          onShow={(next) => setPicked((now) => ({ ...now, [bet]: next }))}
        />
      </div>
      <ErrorText>{historyError}</ErrorText>
      {history && <OddsChart key={bet} bet={bet} history={history} shown={shown} top={ranking[0]} />}
      <SortedTitle {...sort} note={entries.length > 0 && "見出しを押すと、並べ替えます"}>
        出走表
      </SortedTitle>
      {entries.length > 0 ? <Entries rows={entries} {...sort} /> : <p className="muted">出走表はまだありません。</p>}
      <PlayerMemos entries={r.entries} />
      <EntryForms entries={entries} {...sort} />
      <VersusTable entries={r.entries} versus={r.versus} />
      <Memo memo={r.memo ?? ""} onSave={(text) => api.setMemo(place, date, raceNo, text)} />
    </>
  );
}

/** アプリは何も送らず、普段のブラウザに開いてもらう */
function OfficialPage({ place, date, raceNo }: Props) {
  const [error, setError] = useState<string | null>(null);
  const open = () => {
    setError(null);
    api.openResultPage(place, date, raceNo).catch((e) => setError(String(e)));
  };
  return (
    <>
      <button type="button" onClick={open} title="普段のブラウザで開きます。試走とレースの動画のボタンもあります">
        公式の結果のページを開く
      </button>
      <ErrorText>{error}</ErrorText>
    </>
  );
}

interface RaceDeadlineProps extends Props {
  time: string | null;
  checkedAt: string | null;
}

/** 今日のレースにだけ出す。毎秒変わるので、描き直すのはこの行だけにする */
function RaceDeadline({ time, date, ...race }: RaceDeadlineProps) {
  const { now } = useAlerts();
  if (!time || date !== now.slice(0, 10)) return null;
  return (
    <>
      <Deadline {...race} date={date} closeAt={`${date}T${time}:00`} />
      <AlertErrors />
    </>
  );
}

function weatherFacts(w: Weather): string {
  const track = trackLabel(w.situation);
  const facts = [
    w.weather,
    track && `走路状態 ${track}`,
    w.temp !== null && `気温 ${w.temp}℃`,
    w.humid !== null && `湿度 ${w.humid}%`,
    w.roadTemp !== null && `走路温度 ${w.roadTemp}℃`,
  ];
  return facts.filter(Boolean).join(" / ");
}

/**
 * 発走時の天候。なければ、場の天候を出す。当日に取ったものなら、いつのものかを添える。
 * 後の日に取った、中止のレースなどの値は、取ったときではなく当日のもの
 */
function WeatherLine({ race: r, date }: { race: RaceDetail; date: string }) {
  const atStart = weatherFacts(r.atStart);
  const latest = weatherFacts(r.before);
  if (!atStart && !latest) return null;
  const at = r.beforeCheckedAt?.startsWith(date) && `(${timeLabel(r.beforeCheckedAt)} 時点)`;
  return <p className="muted weather">{atStart ? `発走時: ${atStart}` : `場の天候${at || ""}: ${latest}`}</p>;
}

/** 不成立だったことは表の上に1度だけ出すので、備考には事故だけを書く */
function Results({ rows, voided }: { rows: RaceDetail["results"]; voided: boolean }) {
  const reason = (r: RaceDetail["results"][number]) =>
    r.finishOrder === null && (voided ? r.accidentName : finishLabel({ ...r, voided }));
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
            <td>{[reason(r), raceNotes(r)].filter(Boolean).join("、")}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Entries({ rows, ...sort }: SortProps & { rows: RaceDetail["entries"] }) {
  const days = [...new Set(rows.flatMap((e) => e.meeting.map((run) => run.date)))].sort();
  return (
    <table className="entries">
      <thead>
        <tr>
          <SortHead {...sort} id="車番">
            車
          </SortHead>
          <th>選手</th>
          <SortHead {...sort} id="年齢" className="num">
            年齢
          </SortHead>
          <SortHead {...sort} id="ランク">
            ランク
          </SortHead>
          <SortHead {...sort} id="ハンデ" className="num">
            ハンデ
          </SortHead>
          <SortHead {...sort} id="級" className="num">
            級
          </SortHead>
          <th>車名</th>
          <SortHead {...sort} id="期" className="num">
            期
          </SortHead>
          <SortHead {...sort} id="所属">
            所属
          </SortHead>
          <SortHead {...sort} id="試走" className="num">
            試走
          </SortHead>
          {days.length > 0 && (
            <th title="この開催の、このレースより前の着順。1日ごとに、古い日から並べています">
              今節 <small>{dayLabel(days[0]!)}から</small>
            </th>
          )}
        </tr>
      </thead>
      <tbody>
        {rows.map((e) => (
          <tr key={e.carNo} className={e.absent ? "absent" : undefined}>
            <td>
              <Car no={e.carNo} />
            </td>
            <td>
              <Star code={e.playerCode} name={e.playerName} favorite={e.favorite} />{" "}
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
            <td className="num">
              {e.retrial && <small title="再試走のタイムです">再 </small>}
              {seconds(e.trialMs, 2)}
            </td>
            {days.length > 0 && (
              <td>
                {/* 写したときに着順がつながらないよう、間に空白を入れる */}
                {days.map((day) => (
                  <Fragment key={day}>
                    <MeetingDay runs={e.meeting.filter((run) => run.date === day)} />{" "}
                  </Fragment>
                ))}
              </td>
            )}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** 選手に付けたメモ。書き直すのは、選手の画面で */
function PlayerMemos({ entries }: { entries: RaceDetail["entries"] }) {
  const noted = entries.filter((e) => e.playerMemo !== null);
  if (noted.length === 0) return null;
  return (
    <>
      <h4>選手のメモ</h4>
      <table className="player-notes">
        <tbody>
          {noted.map((e) => (
            <tr key={e.carNo}>
              <td>
                <Car no={e.carNo} />
              </td>
              <td>
                <PlayerLink code={e.playerCode} name={e.playerName} />
              </td>
              <td className="memo">{e.playerMemo}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** 1日分の着順。走っていない日も、場所を空けておく */
function MeetingDay({ runs }: { runs: RaceDetail["entries"][number]["meeting"] }) {
  return (
    <span className="slot" title={runs.map((run) => `${dayLabel(run.date)} ${run.raceNo}R`).join("、") || undefined}>
      {runs.map(finishLabel).join("・") || "-"}
    </span>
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
            </td>
            <td>{p.combo ? comboLabel(p.betType, p.combo.split("-")) : "-"}</td>
            <td className="num">{payoutLabel(p)}</td>
            <td className="num">{p.popularity ?? "-"}</td>
            <td className="num">{p.votes?.toLocaleString() ?? "-"}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

interface OddsProps {
  odds: OddsView | null;
  /** 選んだ賭式 */
  bet: OddsView["bets"][number] | undefined;
  onTab: (bet: string) => void;
  jobs: string[];
  onFetch: () => Promise<void>;
  /** レースが不成立か */
  voided: boolean;
  /** 推移に出している買い目。すべて出しているときは `null` で、選ぶ欄を出さない */
  shown: string[] | null;
  onShow: (shown: string[]) => void;
}

function Odds({ odds, bet, onTab, jobs, onFetch, voided, shown, onShow }: OddsProps) {
  const pick = (combo: string, label: string) => {
    const on = shown?.includes(combo) ?? false;
    return (
      <input
        type="checkbox"
        aria-label={`${label} の推移を出す`}
        checked={on}
        disabled={!on && (shown?.length ?? 0) >= MAX_SHOWN}
        title={!on && (shown?.length ?? 0) >= MAX_SHOWN ? `推移に出せるのは ${MAX_SHOWN} つまでです` : undefined}
        onChange={() => shown && onShow(on ? shown.filter((c) => c !== combo) : [...shown, combo])}
      />
    );
  };
  return (
    <div>
      <div className="heading">
        <h4>オッズ</h4>
        <FetchButton jobs={jobs} onFetch={onFetch} title="このレースのオッズだけを取り直します(1件)">
          オッズを取り直す
        </FetchButton>
        {odds && <span className="muted">{timeLabel(odds.checkedAt)} 時点</span>}
      </div>
      {!bet && (
        <p className="muted">
          保存したオッズはありません。
          {voided
            ? "不成立になったレースのオッズは、公式サイトからも消えています。"
            : "公式サイトに残っていれば、「オッズを取り直す」で集められます。"}
        </p>
      )}
      {odds && bet && (
        <>
          <div className="chips">
            {odds.bets.map((b) => (
              <button
                key={b.betType}
                type="button"
                aria-current={b === bet || undefined}
                onClick={() => onTab(b.betType)}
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
                  {shown && <th>推移</th>}
                </tr>
              </thead>
              <tbody>
                {bet.odds.map((o, i) => (
                  <tr key={o.cars.join("-")}>
                    <td className="num">{o.low === null ? "-" : i + 1}</td>
                    <td>{comboLabel(bet.betType, o.cars)}</td>
                    <td className="num">{oddsRange(o.low, o.high)}</td>
                    {shown && <td>{pick(comboKey(o.cars), comboLabel(bet.betType, o.cars))}</td>}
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
