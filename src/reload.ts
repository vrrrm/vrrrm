// 画面の読み直しを止める。読み直すと、見ていた画面も「戻る」の記録も、最初に戻ってしまう

/** F5 と Ctrl+R。Shift や Ctrl を足したものと、キーボードにある「更新」のキーも */
export function isReload(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey">): boolean {
  if (e.key === "F5" || e.key === "BrowserRefresh") return !e.altKey;
  return e.ctrlKey && !e.altKey && e.key.toLowerCase() === "r";
}

/** 右クリックのメニューが、写す、貼り付けるなど、文字のためのものになる所か */
function isForText(e: MouseEvent): boolean {
  if (e.target instanceof Element && e.target.closest("input, textarea")) return true;
  const chosen = getSelection();
  return chosen !== null && !chosen.isCollapsed;
}

export function blockReload() {
  window.addEventListener("keydown", (e) => {
    if (isReload(e)) e.preventDefault();
  });
  // 何もない所のメニューには「更新」が入る
  window.addEventListener("contextmenu", (e) => {
    if (!isForText(e)) e.preventDefault();
  });
}
