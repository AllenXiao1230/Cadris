import { expect, test, type Page } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

async function open(page: Page, name: RegExp) {
  await installCadrisTauriMock(page);
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.getByRole("option", { name: /one.JPG/ })).toBeVisible();
  await page.evaluate(() => {
    const api = (window as any).__TAURI_INTERNALS__;
    const old = api.invoke;
    const mine = { decision: "unreviewed", rating: 5, note: "封面候選" };
    const keep = { decision: "keep", rating: 4, note: "請保留自然光" };
    let adopted = false;
    const job = { id: "12345678", kind: "copy", state: "failed", ready: 1, total: 2,
      destination: "/delivery", title: "複製精選", groups: 2, started: 1797573450, attempts: 1, issues: ["two.RAF · 無法寫入"] };
    api.invoke = async (cmd: string, args: any) => {
      if (cmd === "client_comparison") return {
        packs: [{ id: "abc", title: "山海婚禮" }, { id: "def", title: "第二批" }],
        pack: args.pack || "abc", token: "snapshot", undo: adopted ? "undo-token" : null, missing: 0,
        rows: [
          { id: "one", item: "1", path: "one.JPG", mine: adopted ? keep : mine, client: keep },
          { id: "two", item: "2", path: "two.RAF", mine: keep, client: null },
          { id: "three", item: "3", path: "three.JPG", mine, client: { ...keep, note: "精修" } },
        ],
      };
      if (cmd === "adopt_replies") {
        document.body.dataset.adopt = JSON.stringify(args.request);
        adopted = !args.request.undo;
        return [{ path: "one.JPG", after: adopted ? keep : mine }];
      }
      if (cmd === "delivery_progress") return { ready: 1, failed: 0, total: 3 };
      if (cmd === "delivery_history") return [job, { ...job, id: "paused", title: "山海婚禮", kind: "folder", state: "paused", issues: [] }];
      if (cmd === "resume_delivery") {
        document.body.dataset.retry = args.id + "-" + args.reissue;
        if (args.id === "paused") throw "輸出位置已離線";
        job.state = "done";
        job.ready = 2;
        job.issues = [];
        return args.id;
      }
      if (cmd === "export_proofing_pack") return new Promise((_, reject) => {
        (window as any).pause = () => reject("已暫停，請從交付紀錄繼續。");
      });
      if (cmd === "pause_delivery") return (window as any).pause();
      return old(cmd, args);
    };
  });
  await page.getByRole("button", { name: "交付", exact: true }).click();
  await page.getByRole("menuitem", { name }).click();
  return page.getByRole("dialog");
}

test("comparison scopes batch selection, confirms adoption, and restores a previous decision", async ({ page }) => {
  const dialog = await open(page, /比對與採用/);
  await expect(dialog).toContainText("請保留自然光");
  if (process.env.CADRIS_CAPTURE) await dialog.screenshot({ path: "src-tauri/target/compare180.png" });
  const filter = dialog.getByLabel("回覆篩選");
  await filter.selectOption("mine");
  await expect(dialog.getByText("two.RAF")).toBeVisible();
  await expect(dialog.getByText("one.JPG")).toHaveCount(0);
  await filter.selectOption("chosen");
  await dialog.getByLabel("選取篩選內可採用項目").check();
  await expect(dialog.getByRole("button", { name: "採用所選（2）" })).toBeEnabled();
  await dialog.getByRole("searchbox").fill("one");
  await expect(dialog.getByRole("button", { name: "採用所選（0）" })).toBeDisabled();
  await dialog.getByLabel("星等", { exact: true }).check();
  await dialog.getByLabel("選取篩選內可採用項目").check();
  await dialog.getByRole("button", { name: /採用所選/ }).click();
  await expect(page.locator("body")).not.toHaveAttribute("data-adopt");
  await dialog.getByRole("button", { name: "確認採用" }).click();
  await expect(dialog).toContainText("已採用 1 張");
  expect(JSON.parse((await page.locator("body").getAttribute("data-adopt"))!)).toMatchObject({
    items: ["1"], flags: true, stars: true, notes: false, pack: "abc",
  });
  await dialog.getByRole("button", { name: "復原上次採用" }).click();
  await dialog.getByRole("button", { name: "確認復原" }).click();
  await expect(dialog).toContainText("已復原 1 張");
  await dialog.getByRole("button", { name: "採用 one.JPG" }).click();
  await page.keyboard.press("Escape");
  await expect(dialog.getByText("確認採用")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("history rebinds destinations and distinguishes retry from reissue", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  const dialog = await open(page, /交付紀錄與續傳/);
  await expect(dialog).toContainText("1 / 2 個檔案");
  if (process.env.CADRIS_CAPTURE) await dialog.screenshot({ path: "src-tauri/target/history180.png" });
  await dialog.getByText("僅補傳未完成檔案").click();
  await expect(page.locator("body")).toHaveAttribute("data-retry", "12345678-false");
  await expect(dialog).toContainText("交付完成");
  await dialog.getByText("繼續製作挑片包").click();
  await expect(dialog.getByRole("alert")).toContainText("輸出位置已離線");
  await dialog.getByText("重新輸出新批次").last().click();
  await expect(page.locator("body")).toHaveAttribute("data-retry", "paused-true");
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test("offline proof is protected from Escape until explicitly paused", async ({ page }) => {
  const dialog = await open(page, /匯出離線客戶挑片包/);
  await dialog.getByRole("button", { name: /匯出 .* 張至/ }).click();
  await expect(dialog.getByText("暫停交付")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  await dialog.getByText("暫停交付").click();
  await expect(dialog.getByRole("alert")).toContainText("已暫停");
});
