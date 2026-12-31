import { useContext, useState, type ReactNode } from "react";
import { personName } from "./format";
import { LinksContext, useShared } from "./hooks";

export function ErrorText({ children }: { children?: ReactNode }) {
  return children ? <p role="alert">{children}</p> : null;
}

/** 車番。競走で着る勝負服の色を添える */
export function Car({ no }: { no: number }) {
  return <span className={`car car-${no}`}>{no}</span>;
}

export function PlayerLink({ code, name }: { code: string; name: string }) {
  const { openPlayer } = useContext(LinksContext);
  return (
    <button type="button" className="link" onClick={() => openPlayer(code)}>
      {personName(name)}
    </button>
  );
}

interface FetchProps {
  /** この依頼がすべて終わるまで「取得中」にする */
  jobs: string[];
  onFetch: () => Promise<void>;
  children: ReactNode;
  title?: string;
}

/** 公式サイトから取り直すボタン */
export function FetchButton({ jobs, onFetch, children, title }: FetchProps) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  const waiting = status?.waiting.some((job) => jobs.includes(job)) ?? false;
  const failure = status?.failures.find((f) => jobs.includes(f.job))?.error;
  const stopped = status?.state === "halted";
  const label = stopped ? "停止中" : status && status.waitSeconds > 2 ? `取得まで ${status.waitSeconds} 秒` : "取得中…";

  const click = async () => {
    setError(null);
    try {
      await onFetch();
    } catch (e) {
      setError(String(e));
    }
    refresh();
  };
  return (
    <span className="fetch">
      <button type="button" onClick={click} disabled={waiting} title={title}>
        {waiting ? label : children}
      </button>
      {(error ?? failure) && <span role="alert">{error ?? failure}</span>}
    </span>
  );
}

interface ChoiceProps extends React.ComponentProps<"select"> {
  label: ReactNode;
  /** 選ばないときの表示 */
  none?: string;
  options: readonly (readonly [value: string | number, label: string])[];
}

/** 選ばなければ空の文字になる選択肢 */
export function Choice({ label, none = "指定なし", options, ...select }: ChoiceProps) {
  return (
    <label>
      {label}{" "}
      <select {...select}>
        <option value="">{none}</option>
        {options.map(([value, text]) => (
          <option key={value} value={value}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );
}
