import { useEffect, useRef, useState } from "react";
import { ErrorText } from "./components";
import { useShared } from "./hooks";

interface Props {
  memo: string;
  onSave: (text: string) => Promise<void>;
}

/** 入力が止まるか、欄の外を押すと保存する */
export default function Memo({ memo, onSave }: Props) {
  const { touch } = useShared();
  const [text, setText] = useState(memo);
  const [saved, setSaved] = useState(memo);
  const [error, setError] = useState<string | null>(null);
  // 前の保存が終わってから次を送り、古い内容で上書きしない
  const last = useRef<Promise<void>>(Promise.resolve());

  const save = () => {
    if (text === saved) return;
    last.current = last.current
      .then(() => onSave(text))
      .then(
        () => {
          setSaved(text);
          setError(null);
          touch();
        },
        (e) => setError(`メモを保存できませんでした。${e}`),
      );
  };
  useEffect(() => {
    const timer = setTimeout(save, 800);
    return () => clearTimeout(timer);
  }, [text]);

  return (
    <>
      <h4>メモ</h4>
      <textarea aria-label="メモ" rows={3} value={text} onChange={(e) => setText(e.target.value)} onBlur={save} />
      <p className="muted">{text !== saved ? "入力中" : saved !== "" ? "保存しました" : "入力すると自動で保存します"}</p>
      <ErrorText>{error}</ErrorText>
    </>
  );
}
