import type { ReactNode } from "react";
import type { SortProps } from "../components";

interface Props extends SortProps {
  children: string;
  /** 並べ替えていないときに、見出しの横に出すこと */
  note?: ReactNode;
}

/** 表の見出し。車番順でないときは、何の順かを横に出し、そこから戻せるようにする */
export function SortedTitle({ children, note, sort, onSort }: Props) {
  return (
    <div className="heading sorted">
      <h4>{children}</h4>
      <span className="muted">
        {sort ? (
          <>
            {sort.key}の{sort.reversed && "逆"}順{" "}
            <button type="button" className="link" onClick={() => onSort(null)}>
              車番順に戻す
            </button>
          </>
        ) : (
          note
        )}
      </span>
    </div>
  );
}
