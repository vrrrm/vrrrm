import { createContext, useCallback, useContext, useEffect, useEffectEvent, useMemo, useState, type ReactNode } from "react";
import { api, type CollectorStatus, type RaceRef } from "./api";

interface Shared {
  status: CollectorStatus | null;
  statusError: string | null;
  /** 依頼した直後に、次の確認を待たずに読み直す */
  refresh: () => void;
  /** 保存したデータが変わると変わる値。画面はこれを見て読み直す */
  revision: string;
  /** この画面でデータを書き換えたときに呼ぶ */
  touch: () => void;
  /** 取り込んだ回数。変わったら、開いてあるメモも読み直す */
  imports: number;
  /** メモを外から書き換えたときに呼ぶ */
  imported: () => void;
}

const SharedContext = createContext<Shared | null>(null);

export function SharedProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<CollectorStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [writes, setWrites] = useState(0);
  const [imports, setImports] = useState(0);

  const refresh = useCallback(async () => {
    try {
      const next = await api.collectorStatus();
      setStatus((now) => (JSON.stringify(now) === JSON.stringify(next) ? now : next));
      setStatusError(null);
    } catch (e) {
      setStatusError(String(e));
    }
  }, []);

  useEffect(() => {
    refresh();
    const timer = setInterval(refresh, 1000);
    return () => clearInterval(timer);
  }, [refresh]);

  const touch = useCallback(() => setWrites((n) => n + 1), []);
  const imported = useCallback(() => setImports((n) => n + 1), []);
  const revision = [status?.sentToday, status?.done, status?.failed, status?.queued, writes, imports].join("/");
  const value = useMemo(
    () => ({ status, statusError, refresh, revision, touch, imports, imported }),
    [status, statusError, refresh, revision, touch, imports, imported],
  );
  return <SharedContext value={value}>{children}</SharedContext>;
}

export function useShared(): Shared {
  const shared = useContext(SharedContext);
  if (!shared) throw new Error("SharedProvider の中で使ってください");
  return shared;
}

/** 1人の選手。`rival` があれば、その選手と比べる */
export interface PlayerRef {
  code: string;
  rival?: string;
}

interface Links {
  openRace: (race: RaceRef) => void;
  openPlayer: (code: string, rival?: string) => void;
  openCollect: () => void;
}

export const LinksContext = createContext<Links>({
  openRace: () => {},
  openPlayer: () => {},
  openCollect: () => {},
});

interface Loaded<T> {
  key: string;
  data?: T;
  error?: string;
}

/**
 * 保存したデータを読む。`key` か `revision` が変わると読み直す。
 *
 * 前の `key` の内容は返さない。`keep` が真なら、次が読めるまで前の内容を出しておく。
 */
export function useQuery<T>(
  key: string | null,
  load: () => Promise<T>,
  { revision = "", keep = false }: { revision?: string; keep?: boolean } = {},
): { data?: T; error?: string } {
  const [state, setState] = useState<Loaded<T> | null>(null);
  useEffect(() => {
    if (key === null) return;
    // 後から届いた古い答えで、新しい内容を上書きしない
    let current = true;
    load().then(
      (data) => current && setState({ key, data }),
      (e) => current && setState((s) => ({ key, data: s?.key === key ? s.data : undefined, error: String(e) })),
    );
    return () => {
      current = false;
    };
    // load は key から決まるので、key だけを見る
  }, [key, revision]);
  return state && key !== null && (keep || state.key === key) ? state : {};
}

/** 矢印キーを、もともと使う場所。チェックの欄は使わない */
const OWN_ARROWS = "input:not([type=checkbox]), select, textarea, dialog[open]";

/** ← と → のキーで移る。文字の欄やグラフを使っている間と、画面が隠れている間は動かない */
export function useArrows(left: () => void, right: () => void) {
  const press = useEffectEvent((e: KeyboardEvent) => {
    // グラフは、自分で使ったキーに印を付ける
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const move = { ArrowLeft: left, ArrowRight: right }[e.key];
    if (!move || (e.target instanceof Element && e.target.closest(OWN_ARROWS))) return;
    e.preventDefault();
    move();
  });
  useEffect(() => {
    const listener = (e: KeyboardEvent) => press(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);
}
