import { useState } from "react";
import { api, type PanelState } from "../api";
import { CollectButton, ErrorText, FetchButton } from "../components";
import { jobLabel, PLACES, sendingTime } from "../format";
import { useQuery, useShared } from "../hooks";

export const STATES: Record<PanelState, string> = {
  idle: "待機中",
  running: "収集中",
  paused: "一時停止中",
  halted: "停止しました",
  unavailable: "収集できません",
};

export default function Collect() {
  const { status, refresh, revision } = useShared();
  const { data: overview } = useQuery("overview", api.overview, { revision });
  const [error, setError] = useState<string | null>(null);
  /** `null` なら全場 */
  const [place, setPlace] = useState<number | null>(3);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");

  const act = (action: () => Promise<void>) => () => {
    setError(null);
    action().then(refresh, (e) => setError(String(e)));
  };

  if (!status) return null;
  const { state, queued } = status;
  const unavailable = state === "unavailable";
  return (
    <section className="narrow">
      <h2>データ収集</h2>
      <p>
        <strong>{STATES[state]}</strong>
        {queued > 0 && (
          <>
            {" "}
            残り {queued.toLocaleString()} 件({sendingTime(queued)})
          </>
        )}
      </p>
      <ErrorText>{status.reason}</ErrorText>
      {state === "running" && status.next && (
        <p>
          次: {jobLabel(status.next)}
          {status.waitSeconds > 2 && `(${status.waitSeconds.toLocaleString()} 秒待ってから送ります)`}
        </p>
      )}
      <p>
        今回: 完了 {status.done.toLocaleString()} 件、失敗 {status.failed.toLocaleString()} 件 / 今日の送信:{" "}
        {status.sentToday.toLocaleString()} / {status.dailyLimit.toLocaleString()} 件
      </p>

      <div className="row">
        {state === "running" && (
          <button type="button" onClick={act(api.pause)}>
            一時停止
          </button>
        )}
        {(state === "halted" || (state === "paused" && queued > 0)) && (
          <button type="button" className="primary" onClick={act(api.resume)}>
            再開
          </button>
        )}
        {queued > 0 && !unavailable && (
          <button type="button" onClick={act(api.clear)}>
            残りを取り消す
          </button>
        )}
      </div>

      <fieldset disabled={unavailable}>
        <legend>新しく集める</legend>
        <p className="muted">
          公式サイトへ、2秒以上の間隔で1件ずつ送ります。12レースの日で約50件です。保存済みのものは取りません。
        </p>
        <div className="row">
          <button type="button" onClick={act(api.collectToday)}>
            本日の開催
          </button>
          <button type="button" onClick={act(() => api.collectRecent(null))}>
            全場の最近の開催
          </button>
          <FetchButton jobs={["players"]} onFetch={api.fetchPlayers} title="公式サイトに1件だけ送ります">
            選手の一覧
          </FetchButton>
        </div>
        <div className="row range">
          <label>
            場{" "}
            <select
              value={place ?? ""}
              onChange={(e) => setPlace(e.target.value === "" ? null : Number(e.target.value))}
            >
              <option value="">全場</option>
              {PLACES.map(([code, name]) => (
                <option key={code} value={code}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          {place !== null && (
            <button type="button" onClick={act(() => api.collectRecent(place))}>
              この場の最近の開催
            </button>
          )}
          <label>
            開始日 <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            終了日 <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
        </div>
        <CollectRange place={place} from={from} to={to || from} />
      </fieldset>
      <ErrorText>{error}</ErrorText>

      {status.failures.length > 0 && (
        <details>
          <summary>失敗した依頼</summary>
          <ul>
            {status.failures.map((f) => (
              <li key={f.job}>
                {jobLabel(f.job)}: {f.error}
              </li>
            ))}
          </ul>
        </details>
      )}
      {overview && (
        <>
          <h3>保存したデータ</h3>
          <dl className="facts">
            <div>
              <dt>レース</dt>
              <dd>{overview.races.toLocaleString()}</dd>
            </div>
            <div>
              <dt>選手</dt>
              <dd>{overview.players.toLocaleString()}</dd>
            </div>
            <div>
              <dt>応答</dt>
              <dd>{overview.rawResponses.toLocaleString()}</dd>
            </div>
            <div>
              <dt>データベースの版</dt>
              <dd>{overview.schemaVersion}</dd>
            </div>
          </dl>
        </>
      )}
    </section>
  );
}

/** 開催のあった1日を集めるのに送る、おおよその件数 */
const PER_DAY = 50;

/** 選んだ期間を集めるボタン。何件送るかを、押す前に数える */
function CollectRange({ place, from, to }: { place: number | null; from: string; to: string }) {
  const { revision } = useShared();
  const key = from ? `range/${place}/${from}/${to}` : null;
  const { data, error } = useQuery(key, () => api.planRange(place, from, to), { revision });
  if (!data || data.requests + data.unknown === 0) {
    return (
      <>
        <button type="button" disabled>
          この期間
        </button>
        {data && <p className="muted">今は、この期間に送るものはありません。保存済みか、開催がなかった日です。</p>}
        {!from && <p className="muted">開始日を入れると、送る件数が出ます。終了日が空なら、開始日だけを集めます。</p>}
        <ErrorText>{error}</ErrorText>
      </>
    );
  }
  const { days, requests, unknown } = data;
  return (
    <CollectButton
      count={requests + unknown}
      mayGrow={unknown > 0}
      canAdd
      onCollect={() => api.collectRange(place, from, to)}
      note={
        <>
          {days > 0 && `開催があったと分かっているのは、${days.toLocaleString()} 日分です。`}
          {unknown > 0 &&
            `${days > 0 ? "ほかの" : "開催があったか分からない"} ${unknown.toLocaleString()} 日分は、1件ずつ送って確かめます。開催があれば、1日につき約 ${PER_DAY} 件増えます。`}
          {place === null && "同じ日でも、場ごとに1日と数えています。"}
        </>
      }
    >
      この期間
    </CollectButton>
  );
}
