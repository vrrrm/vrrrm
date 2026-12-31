import { useState, type ReactNode } from "react";
import { api } from "../api";
import { ErrorText } from "../components";
import { importLabel } from "../format";
import { useQuery, useShared } from "../hooks";

export default function Settings({ version }: { version: ReactNode }) {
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

      <h3>集めるデータ</h3>
      <label className="check">
        <input {...check("keepPredictions", api.setKeepPredictions)} /> 公式の予想とコメントも残す
      </label>
      <p className="muted">
        これから集める分だけに効きます。画面には出さず、自分の PC のデータベースに残すだけです。多くはオッズと一緒に届くので、開催から約1か月で取れなくなります。外しても、残した分は消えません。
      </p>

      <h3>更新</h3>
      <label className="check">
        <input {...check("checkUpdates", api.setCheckUpdates)} /> アプリを開いたときに、新しい版があるかを確かめる
      </label>
      <p className="muted">確かめる先は GitHub です。外しても、下のボタンで確かめられます。</p>
      {version}

      <Backup />
    </section>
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
        公式サイトから集め直せないので、ときどき書き出しておくと安心です。書き出したファイルは、別の PC の vrrrm
        にも取り込めます。同じレースや選手のメモが両方にあれば、新しいほうを残します。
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
