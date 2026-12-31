import { useCallback, useEffect, useRef, useState } from "react";
import { api, type AppInfo } from "./api";
import { ErrorText } from "./components";
import { useShared } from "./hooks";

type Check = "none" | "checking" | "latest";

/** アプリの版と、新しい版の有無。設定で止めていなければ、開いたときに一度だけ自動で確かめる */
export function useUpdates() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [found, setFound] = useState<string | null>(null);
  const [state, setState] = useState<Check>("none");
  const [error, setError] = useState<string | null>(null);

  const check = useCallback(async () => {
    setState("checking");
    setError(null);
    try {
      const version = await api.updateCheck();
      setFound(version);
      setState(version ? "none" : "latest");
    } catch (e) {
      setError(String(e));
      setState("none");
    }
  }, []);

  useEffect(() => {
    api.appInfo().then(
      (next) => {
        setInfo(next);
        if (next.checkOnStart) check();
      },
      (e) => setError(String(e)),
    );
  }, [check]);

  return { info, found, state, error, check };
}

type Updates = ReturnType<typeof useUpdates>;

/** 新しい版があるときだけ、どの画面でも上に出す */
export function UpdateBanner({ found }: Updates) {
  const { status } = useShared();
  const dialog = useRef<HTMLDialogElement>(null);
  const [later, setLater] = useState<string | null>(null);
  const [percent, setPercent] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const install = async () => {
    setError(null);
    setPercent(0);
    // 途中で終わるので、入力を受け付けない。開くと入力欄から離れ、書きかけのメモが保存される
    dialog.current?.showModal();
    try {
      await api.updateInstall(setPercent);
    } catch (e) {
      setError(String(e));
      dialog.current?.close();
    }
  };

  if (!found || later === found) return null;
  const collecting = status?.state === "running";
  return (
    <div className="banner notice" role="status">
      <div className="row">
        <strong>新しい版 {found} があります。</strong>
        <button type="button" className="primary" disabled={collecting} onClick={install}>
          更新して再起動
        </button>
        <button type="button" onClick={() => setLater(found)}>
          あとで
        </button>
        {collecting && <span className="muted">収集が終わるか、一時停止すると更新できます。</span>}
      </div>
      <ErrorText>{error}</ErrorText>
      <dialog ref={dialog} closedby="none" aria-label="更新しています">
        <p>
          <strong>{found} に更新しています</strong>
        </p>
        <progress max={100} value={percent} />
        <p className="muted">終わると、自動で開き直します。</p>
      </dialog>
    </div>
  );
}

export function AppVersion({ info, found, state, error, check }: Updates) {
  if (!info) return <ErrorText>{error}</ErrorText>;
  return (
    <>
      <div className="row">
        <span>アプリの版 {info.version}</span>
        {info.updatable && (
          <button type="button" disabled={state === "checking"} onClick={check}>
            更新を確かめる
          </button>
        )}
        <span className="muted" role="status">
          {state === "checking" ? "確かめています…" : state === "latest" ? "最新です" : found && `${found} があります`}
        </span>
      </div>
      <ErrorText>{error}</ErrorText>
    </>
  );
}
