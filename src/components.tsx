import { useContext, useState, type ReactNode } from "react";
import { api } from "./api";
import { personName, sendingTime } from "./format";
import { LinksContext, useShared } from "./hooks";
import { isDescending, nextSort, type Sort } from "./sort";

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

interface StarProps {
  code: string;
  name: string;
  favorite: boolean;
}

/** お気に入りに入れるか、外すボタン */
export function Star({ code, name, favorite }: StarProps) {
  const { touch } = useShared();
  const [error, setError] = useState<string | null>(null);
  const toggle = () =>
    api.setFavorite(code, !favorite).then(
      () => {
        setError(null);
        touch();
      },
      (e) => setError(String(e)),
    );
  return (
    <>
      <button
        type="button"
        className="star"
        aria-pressed={favorite}
        aria-label={`${personName(name)}をお気に入りに入れる`}
        onClick={toggle}
      >
        {favorite ? "★" : "☆"}
      </button>
      <ErrorText>{error}</ErrorText>
    </>
  );
}

export interface SortProps {
  /** `null` なら、元の順 */
  sort: Sort | null;
  onSort: (next: Sort | null) => void;
}

interface SortHeadProps extends SortProps, Omit<React.ComponentProps<"th">, "id"> {
  /** この列の名前。`sort.key` に入る */
  id: string;
  high?: boolean | undefined;
}

/** 押すと、その列で並べ替える見出し */
export function SortHead({ id, high, sort, onSort, children, ...th }: SortHeadProps) {
  const order = sort?.key === id ? (isDescending(sort, high) ? "descending" : "ascending") : undefined;
  return (
    <th {...th} aria-sort={order}>
      <button type="button" className="sort" onClick={() => onSort(nextSort(sort, id))}>
        {children}
      </button>
    </th>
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

interface CollectProps {
  /** 送る件数の見当。多めに見積もる */
  count: number;
  /** 送ってみないと、`count` より増えるかが分からない */
  mayGrow?: boolean;
  /** 集めている間も押せて、後に続けて集める */
  canAdd?: boolean;
  onCollect: () => Promise<void>;
  /** ボタンの名前 */
  children: ReactNode;
  note?: ReactNode;
}

/** まとめて集めるボタン。何件送るかを、押す前に出す */
export function CollectButton({ count, mayGrow, canAdd, onCollect, children, note }: CollectProps) {
  const { status, refresh } = useShared();
  const [error, setError] = useState<string | null>(null);
  const left = status ? Math.max(0, status.dailyLimit - status.sentToday) : count;
  const start = () => {
    setError(null);
    onCollect().then(refresh, (e) => setError(String(e)));
  };
  return (
    <>
      <button type="button" onClick={start} disabled={!canAdd && status?.state === "running"}>
        {children}
      </button>
      <p className="muted">
        {mayGrow ? "まず約" : "最大で約"} {count.toLocaleString()} 件を送ります({sendingTime(count)})。
        {count > left &&
          `今日送れるのは、あと ${left.toLocaleString()} 件です。残りは、日付が変わってから「データ収集」で再開できます。`}
        {note}
      </p>
      <ErrorText>{error}</ErrorText>
    </>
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
