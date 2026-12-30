/** 形の決まっていない応答から、"latest90Result.goodTrackTime.stAve" のような道順で値を拾う */
export function pick(value: unknown, path: string): unknown {
  let current = value;
  for (const key of path.split(".")) {
    if (typeof current !== "object" || current === null) return undefined;
    current = (current as Record<string, unknown>)[key];
  }
  return current;
}

/** 文字か数値だけを文字にする。空や、予想しない形なら `null` */
export function pickText(value: unknown, path: string): string | null {
  const found = pick(value, path);
  if (typeof found === "number") return String(found);
  return typeof found === "string" && found.trim() !== "" ? found.trim() : null;
}

export function pickList(value: unknown, path: string): unknown[] {
  const found = pick(value, path);
  return Array.isArray(found) ? found : [];
}
