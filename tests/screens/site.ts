// 公式サイトの代わりに、PC の中で答える。ボタンを押して送るところから確かめるときに使う
import http from "node:http";
import type { AddressInfo } from "node:net";

/** 送られてきた依頼。`/race_info/` は、セッションを始めるための1件 */
export interface Sent {
  path: string;
  body: any;
}

/** `answer` が返したものを、応答の中身にする。`undefined` なら「該当なし」と答える */
export async function openSite(answer: (sent: Sent) => unknown) {
  const sent: Sent[] = [];
  const server = http.createServer(async (request, response) => {
    let text = "";
    for await (const chunk of request) text += chunk;
    const one = { path: request.url ?? "", body: text ? JSON.parse(text) : null };
    sent.push(one);
    if (one.path === "/race_info/") {
      response.setHeader("Set-Cookie", ["XSRF-TOKEN=t; path=/", "race_info_session=s; path=/"]);
      response.end("<html></html>");
      return;
    }
    const body = answer(one);
    response.setHeader("Content-Type", "application/json");
    response.end(
      JSON.stringify(
        body === undefined
          ? { result: "Error", errors: [{ code: "4101", message: "該当なし" }] }
          : { result: "Success", body },
      ),
    );
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  return {
    sent,
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}
