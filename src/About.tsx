import { useRef, useState } from "react";
import { api, type Licenses } from "./api";
import { ErrorText } from "./components";

const HOME = "https://github.com/vrrrm/vrrrm";

/** アプリの版、作者、ライセンス。どの画面からも開ける */
export default function About({ version }: { version: string | undefined }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [licenses, setLicenses] = useState<Licenses | null>(null);
  const [error, setError] = useState<string | null>(null);

  const open = () => {
    dialog.current?.showModal();
    if (licenses) return;
    setError(null);
    api.licenses().then(setLicenses, (e) => setError(String(e)));
  };

  return (
    <>
      <button type="button" className="link" onClick={open}>
        このアプリについて
      </button>
      <dialog ref={dialog} className="about" closedby="any" aria-labelledby="about-title">
        <div className="heading">
          <h2 id="about-title">vrrrm {version}</h2>
          <button type="button" onClick={() => dialog.current?.close()}>
            閉じる
          </button>
        </div>
        <p>
          オートレースのデータを自分の PC に集めて見る、趣味で作っているアプリです。非公式で、公式サイトや主催者とは関係ありません。
        </p>
        <p>
          使い方と不具合の連絡先: <span className="url">{HOME}</span>
        </p>
        <ErrorText>{error}</ErrorText>
        {licenses && (
          <>
            <h3>ライセンス</h3>
            <pre tabIndex={0} aria-label="vrrrm のライセンス">
              {licenses.app}
            </pre>
            <h3>組み込んでいる部品のライセンス</h3>
            {licenses.parts ? (
              <pre tabIndex={0} aria-label="組み込んでいる部品のライセンス">
                {licenses.parts}
              </pre>
            ) : (
              <p className="muted">開発版には入っていません。配布用に作った版で見られます。</p>
            )}
          </>
        )}
      </dialog>
    </>
  );
}
