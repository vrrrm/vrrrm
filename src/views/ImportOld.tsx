import { useEffect, useState } from "react";
import { api, type Imported, type LegacySummary } from "../api";
import { ErrorText } from "../components";
import { dayLabel } from "../format";
import { useShared } from "../hooks";

/** 旧アプリのデータの取り込み。中身を見せてから入れる */
export default function ImportOld({ onImported }: { onImported: () => void }) {
  const { status, touch } = useShared();
  const [path, setPath] = useState("");
  const [found, setFound] = useState<LegacySummary | null>(null);
  const [withRaces, setWithRaces] = useState(true);
  const [done, setDone] = useState<Imported | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.legacyPath().then(setPath, () => {});
  }, []);

  const run = async (action: () => Promise<void>) => {
    setError(null);
    setDone(null);
    setBusy(true);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const look = () => run(async () => setFound(await api.legacySummary(path)));
  const bring = () =>
    run(async () => {
      setDone(await api.legacyImport(path, withRaces));
      touch();
      onImported();
    });

  const running = status?.state === "running";
  return (
    <details>
      <summary>旧アプリ(No Brakeeeeeeee)のデータを取り込む</summary>
      <p className="muted">
        お気に入り、メモ、集めたレースを移します。旧アプリのデータは読むだけで変えません。公式サイトにも送りません。
      </p>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          look();
        }}
      >
        <input
          type="text"
          className="path"
          aria-label="旧アプリのデータの場所"
          required
          spellCheck={false}
          value={path}
          onChange={(e) => {
            setPath(e.target.value);
            setFound(null);
            setDone(null);
          }}
        />
        <button type="submit" disabled={busy}>
          中身を確かめる
        </button>
      </form>
      {found && (
        <>
          <Found summary={found} />
          <div className="row">
            <label className="check">
              <input type="checkbox" checked={withRaces} onChange={(e) => setWithRaces(e.target.checked)} />
              レースのデータも取り込む
            </label>
            <button type="button" className="primary" disabled={busy || running} onClick={bring}>
              {busy ? "取り込み中…" : "取り込む"}
            </button>
            {running && <span className="muted">収集が終わるか、一時停止すると取り込めます。</span>}
          </div>
        </>
      )}
      {done && <Done result={done} withRaces={withRaces} />}
      <ErrorText>{error}</ErrorText>
    </details>
  );
}

const races = (r: { programs: number; results: number; odds: number }) =>
  `出走表 ${r.programs.toLocaleString()}、結果 ${r.results.toLocaleString()}、オッズ ${r.odds.toLocaleString()} レース`;

function Found({ summary: s }: { summary: LegacySummary }) {
  return (
    <p>
      お気に入り {s.favorites.toLocaleString()} 人、メモ {s.memos.toLocaleString()} 件、{races(s)}
      {s.firstDate && s.lastDate && `(${dayLabel(s.firstDate, true)}〜${dayLabel(s.lastDate, true)})`}
    </p>
  );
}

function Done({ result: r, withRaces }: { result: Imported; withRaces: boolean }) {
  return (
    <div role="status">
      <p>
        取り込みました: お気に入り {r.favorites.toLocaleString()} 人、メモ {r.memos.toLocaleString()} 件
        {withRaces && `、${races(r)}`}。すでにあったものは数えていません。
      </p>
      {r.otherMemos > 0 && (
        <p>新しいアプリに別のメモがある {r.otherMemos.toLocaleString()} 件は、入れていません。</p>
      )}
      {r.unreadable > 0 && <p>読めなかった {r.unreadable.toLocaleString()} 件は、飛ばしました。</p>}
    </div>
  );
}
