import { useState, type ReactNode } from "react";
import { api, type PanelState } from "../api";
import { ErrorText, FetchButton } from "../components";
import { jobLabel, PLACES } from "../format";
import { useQuery, useShared } from "../hooks";
import ImportOld from "./ImportOld";

export const STATES: Record<PanelState, string> = {
  idle: "待機中",
  running: "収集中",
  paused: "一時停止中",
  halted: "停止しました",
  unavailable: "収集できません",
};

interface Props {
  onImported: () => void;
  children: ReactNode;
}

export default function Collect({ onImported, children }: Props) {
  const { status, refresh, revision } = useShared();
  const { data: overview } = useQuery("overview", api.overview, { revision });
  const [error, setError] = useState<string | null>(null);
  const [place, setPlace] = useState(3);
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
            残り {queued.toLocaleString()} 件(少なくとも約 {Math.ceil((queued * 2) / 60)} 分)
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
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            act(() => api.collectRange(place, from, to || from))();
          }}
        >
          <label>
            場{" "}
            <select value={place} onChange={(e) => setPlace(Number(e.target.value))}>
              {PLACES.map(([code, name]) => (
                <option key={code} value={code}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <button type="button" onClick={act(() => api.collectRecent(place))}>
            この場の最近の開催
          </button>
          <label>
            開始日 <input type="date" required value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            終了日 <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
          <button type="submit">この期間</button>
          <span className="muted">終了日が空なら、開始日だけを集めます。</span>
        </form>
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
      <ImportOld onImported={onImported} />
      {children}
    </section>
  );
}
