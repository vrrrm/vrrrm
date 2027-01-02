import { useEffect, useRef, useState } from "react";
import { ErrorText } from "./components";
import { useShared } from "./hooks";

interface Props {
  memo: string;
  onSave: (text: string) => Promise<void>;
}

/** 手が止まったとみなすまでの間 */
const PAUSE_MS = 800;

/** 1文字ごとに保存する。書いている途中でアプリを閉じても、そこまでは残る */
export default function Memo({ memo, onSave }: Props) {
  const { touch } = useShared();
  const [text, setText] = useState(memo);
  /** 書き終えて、保存できた内容 */
  const [done, setDone] = useState(memo);
  const [error, setError] = useState<string | null>(null);
  const newest = useRef(memo);
  const stored = useRef(memo);
  // 前の保存が終わってから次を送り、古い内容で上書きしない
  const last = useRef<Promise<void>>(Promise.resolve());

  const write = async () => {
    // 待っている間に続きが入っていれば、新しいほうだけを送る
    const next = newest.current;
    if (next === stored.current) return;
    await onSave(next);
    stored.current = next;
  };
  const save = () =>
    (last.current = last.current.then(write).then(
      () => setError(null),
      (e) => setError(`メモを保存できませんでした。${e}`),
    ));
  const change = (next: string) => {
    newest.current = next;
    setText(next);
    void save();
  };
  // ほかの画面の読み直しは、書き終えてからにする。保存できていなければ、ここでやり直す
  const finish = async () => {
    if (text === done) return;
    await save();
    setDone(stored.current);
    touch();
  };
  useEffect(() => {
    const timer = setTimeout(finish, PAUSE_MS);
    return () => clearTimeout(timer);
  }, [text]);

  return (
    <>
      <h4>メモ</h4>
      <textarea aria-label="メモ" rows={3} value={text} onChange={(e) => change(e.target.value)} onBlur={finish} />
      <p className="muted">{text !== done ? "入力中" : done !== "" ? "保存しました" : "入力すると自動で保存します"}</p>
      <ErrorText>{error}</ErrorText>
    </>
  );
}
