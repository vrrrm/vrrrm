// 文字の大きさ。拡大するのは Rust の側で、ここは選ぶところとキーだけ
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type TextSize } from "./api";
import { ErrorText } from "./components";

interface TextSizeState {
  size: TextSize | null;
  error: string | null;
  change: (percent: number) => void;
}

/** ＋、−、0 のキー。＋ と − は、日本語と英語のキーボードで場所も `key` の値も違うので、番号で見る。後ろは数字だけのキー */
const KEYS = new Map<number, "up" | "down" | "reset">([
  [187, "up"],
  [107, "up"],
  [189, "down"],
  [109, "down"],
  [48, "reset"],
  [96, "reset"],
]);
const NORMAL = 100;

/** 今の大きさと、変える操作。Ctrl を押しながら ＋、−、0 でも動く */
export function useTextSize(): TextSizeState {
  const [size, setSize] = useState<TextSize | null>(null);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef<TextSize | null>(null);
  // 続けて押しても、押した順に変える
  const last = useRef<Promise<void>>(Promise.resolve());

  const show = useCallback((next: TextSize) => {
    latest.current = next;
    setSize(next);
  }, []);
  useEffect(() => {
    api.textSize().then(show, (e) => setError(String(e)));
  }, [show]);

  const change = useCallback(
    (percent: number) => {
      const now = latest.current;
      if (!now || percent === now.percent) return;
      show({ ...now, percent });
      last.current = last.current
        .then(() => api.setTextSize(percent))
        .then(
          () => setError(null),
          async (e) => {
            setError(String(e));
            await api.textSize().then(show, () => {});
          },
        );
    },
    [show],
  );

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const act = KEYS.get(e.keyCode);
      if (!act || !e.ctrlKey || e.altKey || e.metaKey) return;
      e.preventDefault();
      const now = latest.current;
      if (!now) return;
      const at = now.choices.indexOf(now.percent);
      const next = act === "reset" ? NORMAL : now.choices[at + (act === "up" ? 1 : -1)];
      if (next !== undefined) change(next);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [change]);

  return { size, error, change };
}

export function TextSizeSetting({ size, error, change }: TextSizeState) {
  return (
    <>
      <h3>文字の大きさ</h3>
      <ErrorText>{error}</ErrorText>
      <div className="row">
        <label>
          画面全体を{" "}
          <select
            aria-label="文字の大きさ"
            value={size?.percent ?? ""}
            disabled={!size}
            onChange={(e) => change(Number(e.target.value))}
          >
            {size?.choices.map((percent) => (
              <option key={percent} value={percent}>
                {percent}%{percent === NORMAL && "(初めの大きさ)"}
              </option>
            ))}
          </select>{" "}
          で出す
        </label>
      </div>
      <p className="muted">
        どの画面でも、Ctrl キーを押しながら + か - を押すと変えられ、0 で初めの大きさに戻ります。次に開いたときも、同じ大きさで出します。
      </p>
    </>
  );
}
