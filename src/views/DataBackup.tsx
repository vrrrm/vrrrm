import { useState } from "react";
import { api, type DataSummary, type RestorePlan, type SavedData } from "../api";
import { ErrorText } from "../components";
import { dayLabel, sizeLabel, timeLabel } from "../format";
import { useQuery, useShared } from "../hooks";

/** 入れ替えた後に画面を読み直すので、前のデータの場所を、ここに覚えておく */
const KEPT = "restore-kept";

const savedLabel = (saved: SavedData) =>
  `${saved.races.toLocaleString()} レースとメモ ${saved.memos} 件、お気に入り ${saved.favorites} 人の控え(${sizeLabel(saved.bytes)})を作りました。${saved.path}`;

/** 最後に控えを作った日と、知らせるか */
function useBackupState() {
  const { revision } = useShared();
  return useQuery("backup", api.backupState, { revision, keep: true }).data;
}

/** 集めたデータもメモも入った、まるごとの控え */
export default function DataBackup() {
  const { touch } = useShared();
  const state = useBackupState();
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [plan, setPlan] = useState<RestorePlan | null>(null);

  const act = (doing: string, action: () => Promise<void>) => async () => {
    setBusy(doing);
    setError(null);
    setMessage(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
    setBusy(null);
  };
  const save = async () => {
    const saved = await api.saveData();
    if (!saved) return;
    setMessage(savedLabel(saved));
    touch();
  };
  const choose = async () => setPlan(await api.planRestore());
  const restore = async () => {
    sessionStorage.setItem(KEPT, await api.restore());
    // 開いているレースや選手が、控えにはないかもしれない
    location.reload();
  };
  const cancel = async () => {
    await api.cancelRestore();
    setPlan(null);
  };
  return (
    <>
      <h3>データの控え</h3>
      <p className="muted">
        集めたデータ、メモ、お気に入り、設定を、まるごと1つのファイルに写します。メモと、締切までのオッズの動きは、後から集め直せないので、ときどき作って、この
        PC の外に置いておくと安心です。公式サイトのデータが入っているので、ほかの人には渡さないでください。
      </p>
      {state && (
        <p>
          {state.madeAt ? `最後に作ったのは ${dayLabel(state.madeAt.slice(0, 10), true)} です。` : "作った記録は、まだありません。"}
          <span className="muted">30 日以上たつと、画面の上で知らせます。</span>
        </p>
      )}
      <div className="row">
        <button type="button" disabled={!!busy || !!plan} onClick={act("控えを作っています…", save)}>
          控えを作る
        </button>
        <button type="button" disabled={!!busy || !!plan} onClick={act("控えを確かめています…", choose)}>
          控えから戻す
        </button>
      </div>
      {plan && (
        <>
          <table className="plan">
            <thead>
              <tr>
                <th />
                <th>選んだ控え</th>
                <th>いまのデータ</th>
              </tr>
            </thead>
            <tbody>
              {ROWS.map(([label, show]) => (
                <tr key={label}>
                  <th>{label}</th>
                  <td>{show(plan.backup)}</td>
                  <td>{show(plan.mine)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p>
            いまのデータを、選んだ控えの中身に入れ替えます。控えにないデータやメモは、画面から消えます。いまのデータは、先に別のファイルに残します。
          </p>
          <div className="row">
            <button
              type="button"
              className="primary"
              disabled={!!busy}
              onClick={act("いまのデータを残してから、入れ替えています…", restore)}
            >
              入れ替える
            </button>
            <button type="button" disabled={!!busy} onClick={act("やめています…", cancel)}>
              やめる
            </button>
          </div>
        </>
      )}
      {(busy || message) && <p role="status">{busy ?? message}</p>}
      <ErrorText>{error}</ErrorText>
    </>
  );
}

/** しばらく控えを作っていないときだけ、どの画面でも上に出す */
export function BackupReminder() {
  const { touch } = useShared();
  const state = useBackupState();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const act = (action: () => Promise<void>) => async () => {
    setBusy(true);
    setError(null);
    try {
      await action();
      touch();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const save = async () => {
    const saved = await api.saveData();
    if (saved) setMessage(savedLabel(saved));
  };
  if (!message && !state?.due) return null;
  return (
    <div className="banner notice" role="status">
      <div className="row">
        {message ?? (
          <strong>
            {state?.madeAt
              ? `データの控えを、${dayLabel(state.madeAt.slice(0, 10), true)} から作っていません。`
              : "データの控えを作った記録がありません。"}
          </strong>
        )}
        {message ? (
          <button type="button" onClick={() => setMessage(null)}>
            閉じる
          </button>
        ) : (
          <>
            <button type="button" disabled={busy} onClick={act(save)}>
              控えを作る
            </button>
            <button type="button" disabled={busy} onClick={act(api.putOffBackup)}>
              あとで
            </button>
          </>
        )}
      </div>
      <ErrorText>{error}</ErrorText>
    </div>
  );
}

const ROWS: [label: string, show: (d: DataSummary) => string][] = [
  ["集めたレース", (d) => `${d.races.toLocaleString()} レース`],
  ["最も新しい開催日", (d) => (d.lastDate ? dayLabel(d.lastDate, true) : "なし")],
  ["最後に集めた時刻", (d) => (d.fetchedAt ? timeLabel(d.fetchedAt) : "なし")],
  ["メモ", (d) => `${d.memos} 件`],
  ["お気に入り", (d) => `${d.favorites} 人`],
];

/** 控えから戻した後に、前のデータの場所を出す */
export function Restored() {
  const [kept, setKept] = useState(() => sessionStorage.getItem(KEPT));
  if (!kept) return null;
  return (
    <div className="banner notice" role="status">
      <div className="row">
        <strong>控えの中身に入れ替えました。</strong>
        <button
          type="button"
          onClick={() => {
            sessionStorage.removeItem(KEPT);
            setKept(null);
          }}
        >
          閉じる
        </button>
      </div>
      <p>それまでのデータは {kept} に残しました。「控えから戻す」で選べば、元に戻せます。要らなくなったら、消して構いません。</p>
    </div>
  );
}
