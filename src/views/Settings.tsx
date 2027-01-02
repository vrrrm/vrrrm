import { useState, type ReactNode } from "react";
import { AlertErrors, useAlerts } from "../alerts";
import { api } from "../api";
import { ErrorText } from "../components";
import { importLabel } from "../format";
import { useQuery, useShared } from "../hooks";
import DataBackup from "./DataBackup";

export default function Settings({ textSize, version }: { textSize: ReactNode; version: ReactNode }) {
  const { touch } = useShared();
  const { data, error: failure } = useQuery("settings", api.settings);
  /** 押してから保存が終わるまでの分も含めた、今の値 */
  const [changed, setChanged] = useState<Partial<NonNullable<typeof data>>>({});
  const [error, setError] = useState<string | null>(null);
  const check = (name: keyof NonNullable<typeof data>, save: (on: boolean) => Promise<void>) => ({
    type: "checkbox",
    checked: changed[name] ?? data?.[name] ?? false,
    disabled: !data,
    onChange: ({ target: { checked } }: { target: { checked: boolean } }) => {
      setError(null);
      setChanged((now) => ({ ...now, [name]: checked }));
      save(checked).then(touch, (e) => {
        setError(`設定を保存できませんでした。${e}`);
        setChanged((now) => ({ ...now, [name]: !checked }));
      });
    },
  });
  return (
    <section className="narrow">
      <h2>設定</h2>
      <ErrorText>{error ?? failure}</ErrorText>

      {textSize}

      <h3>集めるデータ</h3>
      <label className="check">
        <input {...check("keepPredictions", api.setKeepPredictions)} /> 公式の予想とコメントも残す
      </label>
      <p className="muted">
        これから集める分だけに効きます。画面には出さず、自分の PC のデータベースに残すだけです。多くはオッズと一緒に届き、公式サイトにいつまで残るかは分かっていません。外しても、残した分は消えません。
      </p>

      <AlertSettings />

      <h3>更新</h3>
      <label className="check">
        <input {...check("checkUpdates", api.setCheckUpdates)} /> アプリを開いたときに、新しい版があるかを確かめる
      </label>
      <p className="muted">確かめる先は GitHub です。外しても、下のボタンで確かめられます。</p>
      {version}

      <Backup />
      <DataBackup />
    </section>
  );
}

function AlertSettings() {
  const { view, change } = useAlerts();
  const [tried, setTried] = useState(false);
  return (
    <>
      <h3>締切前の知らせ</h3>
      <AlertErrors />
      <div className="row">
        <label>
          投票の締切の{" "}
          <select
            value={view?.minutes ?? ""}
            disabled={!view}
            onChange={(e) => change(() => api.setAlertMinutes(Number(e.target.value)))}
          >
            {view?.choices.map((m) => (
              <option key={m} value={m}>
                {m} 分前
              </option>
            ))}
          </select>{" "}
          に知らせる
        </label>
        <button
          type="button"
          onClick={() => {
            setTried(true);
            change(api.tryAlert);
          }}
        >
          試しに知らせる
        </button>
      </div>
      {tried && !view?.error && (
        <p role="status">
          Windows に通知を頼みました。出ないときは、Windows の「設定」の「システム」にある「通知」で、vrrrm
          の通知と「応答不可」を確かめてください。
        </p>
      )}
      <p className="muted">
        「本日の開催」かレースの画面で選んだレースだけを知らせます。このアプリを開いている間だけ働き、公式サイトには何も送りません。
      </p>
    </>
  );
}

/** メモとお気に入りは集め直せないので、控えを取れるようにする */
function Backup() {
  const { imported } = useShared();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const act = (action: () => Promise<string | null>) => async () => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      setMessage(await action());
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const write = async () => {
    const saved = await api.exportUserData();
    return saved && `メモ ${saved.memos} 件とお気に入り ${saved.favorites} 人を書き出しました。${saved.path}`;
  };
  const read = async () => {
    const done = await api.importUserData();
    if (done) imported();
    return done && importLabel(done);
  };
  return (
    <>
      <h3>メモとお気に入り</h3>
      <p className="muted">
        メモとお気に入りだけを書き出します。取り込んでも、手元のデータは消えないので、別の PC の vrrrm に写すときにも使えます。同じレースや選手のメモが両方にあれば、新しいほうを残します。
      </p>
      <div className="row">
        <button type="button" disabled={busy} onClick={act(write)}>
          ファイルに書き出す
        </button>
        <button type="button" disabled={busy} onClick={act(read)}>
          ファイルから取り込む
        </button>
      </div>
      {message && <p role="status">{message}</p>}
      <ErrorText>{error}</ErrorText>
    </>
  );
}
