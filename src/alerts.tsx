import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { api, type AlertRow, type AlertView } from "./api";
import { ErrorText } from "./components";
import { remaining, timeLabel } from "./format";
import { useShared } from "./hooks";

type RaceKey = Pick<AlertRow, "place" | "date" | "raceNo">;

interface Alerts {
  view: AlertView | null;
  /** 今の日本時間。"2026-12-31T16:30:05" の形なので、文字のまま比べられる */
  now: string;
  error: string | null;
  /** 知らせを変え、読み直す */
  change: (action: () => Promise<void>) => void;
}

const AlertsContext = createContext<Alerts | null>(null);

/** 画面の時計は、PC の時差に関わらず、アプリの日本時間に合わせる */
const instant = (stamp: string) => Date.parse(`${stamp}Z`);

export function AlertsProvider({ children }: { children: ReactNode }) {
  const { revision } = useShared();
  const [view, setView] = useState<AlertView | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [offset, setOffset] = useState(9 * 3_600_000);
  const [now, setNow] = useState("");

  const load = useCallback(async () => {
    try {
      const next = await api.alerts();
      setView(next);
      setOffset(instant(next.now) - Date.now());
      setLoadError(null);
    } catch (e) {
      setLoadError(String(e));
    }
  }, []);

  // 時刻を取り直したときと、知らせたときに読み直す
  useEffect(() => void load(), [load, revision]);
  useEffect(() => {
    const listening = listen("alerts", load);
    return () => void listening.then((stop) => stop());
  }, [load]);
  useEffect(() => {
    const tick = () => setNow(new Date(Date.now() + offset).toISOString().slice(0, 19));
    tick();
    const timer = setInterval(tick, 1000);
    return () => clearInterval(timer);
  }, [offset]);

  const change = useCallback(
    async (action: () => Promise<void>) => {
      setError(null);
      try {
        await action();
      } catch (e) {
        setError(String(e));
      }
      await load();
    },
    [load],
  );
  return <AlertsContext value={{ view, now, error: error ?? loadError, change }}>{children}</AlertsContext>;
}

export function useAlerts(): Alerts {
  const alerts = useContext(AlertsContext);
  if (!alerts) throw new Error("AlertsProvider の中で使ってください");
  return alerts;
}

/** 知らせを変えられなかった理由と、通知を出せなかった理由 */
export function AlertErrors() {
  const { view, error } = useAlerts();
  return <ErrorText>{error ?? view?.error}</ErrorText>;
}

interface DeadlineProps extends RaceKey {
  closeAt: string | null;
  checkedAt: string | null;
}

export const findAlert = (view: AlertView, { place, date, raceNo }: RaceKey) =>
  view.races.find((r) => r.place === place && r.date === date && r.raceNo === raceNo);

/** 締切までの残りと、知らせるかを選ぶボタン。締め切った後は、締め切ったことだけを出す */
export function Deadline({ place, date, raceNo, closeAt, checkedAt }: DeadlineProps) {
  const { view, now, change } = useAlerts();
  if (!closeAt || !view || !now) return null;
  const close = closeAt.slice(11, 16);
  if (closeAt <= now) return <p className="muted">投票は {close} に締め切りました。</p>;
  const alert = findAlert(view, { place, date, raceNo });
  const toggle = () =>
    change(() => (alert ? api.removeAlert(place, date, raceNo) : api.addAlert(place, date, raceNo)));
  return (
    <div className="row deadline">
      <span>
        締切 {close} まで <strong>{remaining(now, closeAt)}</strong>
      </span>
      <button type="button" className="toggle" aria-pressed={alert !== undefined} onClick={toggle}>
        締切前に知らせる
      </button>
      <span className="muted">
        {alert?.notifiedAt
          ? `${alert.notifiedAt.slice(11, 16)} に知らせました。`
          : alert && `${view.minutes} 分前に知らせます。`}
        {checkedAt && `${checkedAt.startsWith(date) ? checkedAt.slice(11, 16) : timeLabel(checkedAt)} に確かめた時刻です。`}
      </span>
    </div>
  );
}
