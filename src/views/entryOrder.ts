import type { RaceDetail } from "../api";
import { rankValue, type Sort, type SortColumn, sortRows } from "../sort";
import { FORM_COLUMNS } from "./formColumns";

export type Entry = RaceDetail["entries"][number];

/** 出走表の列。近況と成績の列と合わせて、3つの表を同じ順に並べる */
const COLUMNS = new Map<string, SortColumn<Entry>>([
  ["車番", { value: (e) => e.carNo }],
  ["年齢", { value: (e) => e.age }],
  ["ランク", { value: (e) => rankValue(e.rank) }],
  ["ハンデ", { value: (e) => e.handicapM }],
  ["級", { value: (e) => e.bikeClass }],
  ["期", { value: (e) => (e.graduation ? Number(e.graduation) || null : null) }],
  ["所属", { value: (e) => e.homePlace }],
  ["試走", { value: (e) => e.trialMs }],
  ...[...FORM_COLUMNS].map(
    ([key, { value, high }]) =>
      [key, { value: (e: Entry) => e.form && value(e.form), ...(high && { high }) }] as const,
  ),
]);

export const sortEntries = (entries: readonly Entry[], sort: Sort | null) => sortRows(entries, sort, COLUMNS);
