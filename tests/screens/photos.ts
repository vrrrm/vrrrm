// README の写真を、架空のデータから撮り直す。使い方: npm run photos
import path from "node:path";
import { makeDemo, openApp, openDay, removeDemo, ROOT, yesterday } from "./app.ts";

const file = (name: string) => path.join(ROOT, "docs/images", `${name}.png`);
const demo = makeDemo();
const app = await openApp(demo);
try {
  await openDay(app, yesterday(demo.db));
  await app.click(".chips button", "12R");
  await app.until("figure.chart", "単勝オッズの推移");
  await app.photo(file("race"), 932);
  await app.photo(file("odds"), 932, "figure.chart:has(.history-odds)");
  await app.click("table.results button");
  await app.until("figure.chart", "着順の推移");
  await app.click("figure.chart .chips button", "競走タイム");
  await app.js(`[...document.querySelectorAll(".content h4")].find((e) => e.checkVisibility() && e.textContent === "走路状態ごと").scrollIntoView()`);
  await app.photo(file("player"), 890);
} finally {
  await app.close();
  removeDemo(demo.dir);
}
