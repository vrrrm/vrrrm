// 表の並べ替え。見出しを押すたびに、良い順、その逆、元の順と替わる

export interface Sort {
  key: string;
  /** 良い順の逆か */
  reversed: boolean;
}

export interface SortColumn<T> {
  /** 値がなければ `null`。どちらの順でも、いちばん下に置く */
  value: (row: T) => number | null;
  /** 大きいほうが良いか。タイムやランクは、小さいほうが良い */
  high?: boolean;
}

export function nextSort(now: Sort | null, key: string): Sort | null {
  if (now?.key !== key) return { key, reversed: false };
  return now.reversed ? null : { key, reversed: true };
}

/** 大きいほうから並んでいるか */
export const isDescending = (sort: Sort, high = false) => sort.reversed !== high;

/** 値が同じ行は、元の順のまま並べる */
export function sortRows<T>(rows: readonly T[], sort: Sort | null, columns: ReadonlyMap<string, SortColumn<T>>): T[] {
  const column = sort && columns.get(sort.key);
  if (!column) return [...rows];
  const sign = isDescending(sort, column.high) ? -1 : 1;
  return rows
    .map((row) => ({ row, value: column.value(row) }))
    .sort((a, b) => {
      if (a.value === null || b.value === null) return Number(a.value === null) - Number(b.value === null);
      return sign * (a.value - b.value);
    })
    .map(({ row }) => row);
}

/** ランクを上から数えた値。"S-1" がいちばん小さい。級の中は番号の順 */
export function rankValue(rank: string | null): number | null {
  const [, grade, no] = rank?.match(/^([SAB])-(\d+)$/) ?? [];
  return grade && no ? "SAB".indexOf(grade) * 10_000 + Number(no) : null;
}
