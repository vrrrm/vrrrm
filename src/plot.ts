/** 折れ線の形。`null` の所では線を切る */
export const linePath = (points: readonly (readonly [number, number] | null)[]) =>
  points.map((p, i) => (p ? `${points[i - 1] ? "L" : "M"}${p[0]},${p[1]}` : "")).join("");

/** 値をすべて含む、きりのよい目盛り。小さい順に、2本から5本。値は整数のミリ秒 */
export function niceTicks(values: readonly number[]): number[] {
  const [low, high] = [Math.min(...values), Math.max(...values)];
  const span = (step: number) => Math.max(1, Math.ceil(high / step) - Math.floor(low / step));
  let step = 10;
  for (const factor of [2, 2.5, 2, 2, 2.5, 2, 2, 2.5, 2]) if (span(step) > 4) step *= factor;
  const first = Math.floor(low / step);
  return Array.from({ length: span(step) + 1 }, (_, i) => (first + i) * step);
}

/** 上から順に並んだ位置を、`gap` 以上離す。はみ出す分は、下から詰め直す */
export function spread(ys: readonly number[], gap: number, bottom: number): number[] {
  const out = [...ys];
  for (let i = 1; i < out.length; i++) out[i] = Math.max(out[i]!, out[i - 1]! + gap);
  for (let i = out.length - 1; i >= 0; i--) out[i] = Math.min(out[i]!, bottom - (out.length - 1 - i) * gap);
  return out;
}

/** 重ならずに文字を出せる目盛りの番号。最後は必ず出す */
export function pickLabels(xs: readonly number[], gap: number): number[] {
  const end = xs.length - 1;
  const picked: number[] = [];
  for (let i = 0; i < end; i++) {
    const before = picked.at(-1);
    if (xs[end]! - xs[i]! >= gap && (before === undefined || xs[i]! - xs[before]! >= gap)) picked.push(i);
  }
  return end < 0 ? [] : [...picked, end];
}
