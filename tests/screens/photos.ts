// README の写真を、架空のデータから撮り直す。使い方: npm run photos
import path from "node:path";
import { makeDemo, openApp, removeDemo, ROOT } from "./app.ts";

const file = (name: string) => path.join(ROOT, "docs/images", `${name}.png`);
const demo = makeDemo();
const app = await openApp(demo);
try {
  await app.click("button.tab", "開催・レース");
  await app.click("aside button.item", "3日目");
  await app.click(".chips button", "12R");
  await app.until("figure.chart", "単勝オッズの推移");
  await app.photo(file("race"), 932);
  await app.photo(file("odds"), 932, "figure.chart:has(.history-odds)");
  await app.click("table.results button");
  await app.until("figure.chart", "着順の推移");
  await app.photo(file("player"), 890);
} finally {
  await app.close();
  removeDemo(demo.dir);
}
