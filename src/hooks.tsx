import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { api, type CollectorStatus, type RaceRef } from "./api";
import { go, START, step, type Trail, type View, viewOf } from "./trail";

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

interface Links {
  openRace: (race: RaceRef) => void;
  openPlayer: (code: string, rival?: string) => void;
  /** 開催の一覧を開く。選んでいた開催は変えない */
  openDays: () => void;
  openCollect: () => void;
}

export const LinksContext = createContext<Links>({
  openRace: () => {},
  openPlayer: () => {},
  openDays: () => {},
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

/** 見えている画面の、縦に動く部分 */
function scroller(): Element | undefined {
  const main = [...document.querySelectorAll("main")].find((e) => e.checkVisibility());
  return main?.querySelector(".content") ?? main;
}

/** 戻った画面の中身が届くまでの間。届くたびに高さが変わるので、その間は位置を合わせ続ける */
const SETTLE_MS = 1000;
const TOUCHES = ["wheel", "pointerdown", "keydown"] as const;

/** 前に見ていた位置に戻す。人が動かし始めたら、やめる */
function keepAt(top: number): () => void {
  const end = performance.now() + SETTLE_MS;
  let frame = 0;
  const stop = () => {
    cancelAnimationFrame(frame);
    for (const type of TOUCHES) window.removeEventListener(type, stop, true);
  };
  const hold = () => {
    const box = scroller();
    if (box && Math.abs(box.scrollTop - top) >= 1) box.scrollTop = top;
    if (performance.now() < end) frame = requestAnimationFrame(hold);
    else stop();
  };
  for (const type of TOUCHES) window.addEventListener(type, stop, true);
  hold();
  return stop;
}

/** マウスの横にある「戻る」と「進む」のボタン */
const SIDE_BUTTONS = new Map<number, -1 | 1>([
  [3, -1],
  [4, 1],
]);

/** 今の画面と、移る、戻る、進むの操作。Alt+← →と、マウスの横のボタンでも動く */
export function useTrail() {
  const [trail, setTrail] = useState(START);
  const view = viewOf(trail);
  const latest = useRef(trail);
  /** 画面ごとの、離れたときの位置 */
  const tops = useRef(new WeakMap<View, number>());
  const returned = useRef(false);

  const move = useCallback((next: Trail, back: boolean) => {
    if (next === latest.current) return;
    // 書きかけのメモは、欄を離れると、ほかの画面にも伝わる
    if (document.activeElement instanceof HTMLTextAreaElement) document.activeElement.blur();
    tops.current.set(viewOf(latest.current), scroller()?.scrollTop ?? 0);
    returned.current = back;
    latest.current = next;
    setTrail(next);
  }, []);
  const open = useCallback((change: Partial<View>) => move(go(latest.current, change), false), [move]);
  const turn = useCallback(
    (by: -1 | 1) => {
      if (!document.querySelector("dialog[open]")) move(step(latest.current, by), true);
    },
    [move],
  );

  useEffect(() => {
    if (!returned.current) return;
    returned.current = false;
    return keepAt(tops.current.get(view) ?? 0);
  }, [view]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const by = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : undefined;
      if (!by || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      turn(by);
    };
    const mouse = (e: MouseEvent) => {
      const by = SIDE_BUTTONS.get(e.button);
      if (!by) return;
      e.preventDefault();
      turn(by);
    };
    window.addEventListener("keydown", key);
    window.addEventListener("mouseup", mouse);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("mouseup", mouse);
    };
  }, [turn]);

  return { view, open, turn, canBack: trail.at > 0, canForward: trail.at < trail.views.length - 1 };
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
