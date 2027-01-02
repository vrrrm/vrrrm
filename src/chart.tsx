import { useCallback, useState, type KeyboardEvent, type PointerEvent } from "react";

/**
 * 要素の今の幅。グラフを縮小せずに幅だけ合わせ、狭い窓でも文字の大きさを保つ。
 * 測るのは1度描いた後なので、`svg` の高さは別に決めておく。幅から決めさせると、グラフより下が後からずれる
 */
export function useWidth() {
  const [width, setWidth] = useState(720);
  const ref = useCallback((element: HTMLDivElement) => {
    const observer = new ResizeObserver(() => {
      // 隠れている間は 0 になる
      if (element.clientWidth > 0) setWidth(element.clientWidth);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

/** グラフの中の座標で見た、ポインタの位置。`width` は viewBox の幅 */
export function pointerAt(e: PointerEvent<SVGSVGElement>, width: number) {
  const box = e.currentTarget.getBoundingClientRect();
  const scale = width / box.width;
  return { x: (e.clientX - box.left) * scale, y: (e.clientY - box.top) * scale };
}

export const clamp = (n: number, max: number) => Math.min(max, Math.max(0, n));

/** 矢印キーを、横と縦の移動にする。ほかのキーと、画面を戻る Alt+← などは `null` */
export function arrowKey(e: KeyboardEvent): { dx: number; dy: number } | null {
  const move = {
    ArrowLeft: { dx: -1, dy: 0 },
    ArrowRight: { dx: 1, dy: 0 },
    ArrowUp: { dx: 0, dy: -1 },
    ArrowDown: { dx: 0, dy: 1 },
  }[e.key];
  if (!move || e.altKey) return null;
  e.preventDefault();
  return move;
}

/** 買い目の札の幅。数字と矢印は、ほぼ同じ幅の字で並ぶ */
export const comboWidth = (text: string) => 12 + [...text].reduce((sum, c) => sum + (c === "→" ? 12 : 7), 0);

/** グラフの中の買い目。左端が `x` */
export function ComboMark({ text, x, y, strong }: { text: string; x: number; y: number; strong?: boolean }) {
  const width = comboWidth(text);
  return (
    <g className="mark combo" transform={`translate(${x} ${y})`} data-strong={strong || undefined}>
      <rect y={-9} width={width} height={18} rx={4} />
      <text x={width / 2} y={4} textAnchor="middle">
        {text}
      </text>
    </g>
  );
}

/** グラフの中の車番。色は表の車番と同じ */
export function CarMark({ no, x, y, strong }: { no: number; x: number; y: number; strong?: boolean }) {
  return (
    <g className={`mark car-${no}`} transform={`translate(${x} ${y})`} data-strong={strong || undefined}>
      <rect x={-10} y={-9} width={20} height={18} rx={4} />
      <text y={4} textAnchor="middle">
        {no}
      </text>
    </g>
  );
}
