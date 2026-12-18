import { test, expect, type Page } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

async function openLibrary(page: Page) {
  await installCadrisTauriMock(page);
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.getByRole("option", { name: /one.JPG/ })).toBeVisible();
}
const menu = async (page: Page, name: RegExp) => {
  await page.getByRole("button", { name: "交付", exact: true }).click();
  await page.getByRole("menuitem", { name }).click();
};

test("rejects a late note echo and saves the newer draft after blur", async ({ page }) => {
  await openLibrary(page);
  await page.evaluate(() => {
    const api = (window as any).__TAURI_INTERNALS__;
    const old = api.invoke;
    api.invoke = async (cmd: string, args: any) => {
      if (cmd !== "save_photo_note") return old(cmd, args);
      document.body.dataset.lastNote = args.note;
      if (args.note === "A") await new Promise(resolve => { (window as any).finishNote = resolve; });
    };
  });
  await page.getByRole("option", { name: /one.JPG/ }).dblclick();
  const note = page.getByPlaceholder(/輸入交片或修圖備註/);
  await note.fill("A");
  await expect(page.locator("body")).toHaveAttribute("data-last-note", "A");
  await note.fill("AB");
  await page.evaluate(() => (window as any).finishNote());
  await note.blur();
  await expect(page.locator("body")).toHaveAttribute("data-last-note", "AB");
  await expect(note).toHaveValue("AB");
});

test("partial XMP failure prompts a targeted retry", async ({ page }) => {
  await openLibrary(page);
  await page.evaluate(() => {
    const api = (window as any).__TAURI_INTERNALS__;
    const old = api.invoke;
    api.invoke = async (cmd: string, args: any) => {
      if (cmd !== "sync_xmp_sidecars") return old(cmd, args);
      if (!args.relativePaths) return { written: 2, skipped: 0, failed: ["one.xmp · 唯讀"], retryPaths: ["one.JPG"] };
      document.body.dataset.retry = args.relativePaths.join(",");
      return { written: 1, skipped: 0, failed: [] };
    };
  });
  await menu(page, /寫入同目錄/);
  await expect(page.getByRole("dialog")).toContainText("one.xmp · 唯讀");
  await page.getByText("重試失敗項目").click();
  await expect(page.locator("body")).toHaveAttribute("data-retry", "one.JPG");
});

test("client responses are previewed before a separate confirmed write", async ({ page }) => {
  await openLibrary(page);
  await page.evaluate(() => {
    const api = (window as any).__TAURI_INTERNALS__;
    const old = api.invoke;
    api.invoke = async (cmd: string, args: any) => {
      if (cmd !== "client_feedback") return old(cmd, args);
      if (!args.jsonPath) {
        if (args.confirm) document.body.dataset.undo = args.confirm;
        return { rows: [], undoBatch: args.confirm ? null : "batch", undoCount: 1 };
      }
      if (args.confirm) document.body.dataset.confirm = args.confirm;
      return {token:"checked", rows:[{path:"one.JPG", decision:"keep", rating:5,note:"封面",changed:true,previous:{decision:"keep",rating:4,note:"原回覆"},photographer:{decision:"keep",rating:3,note:"攝影師備註"}}], duplicate:0, unmatched:0,legacy:true};
    };
  });
  await menu(page, /匯入客戶回覆/);
  await expect(page.getByRole("dialog")).toContainText("封面");
  await expect(page.getByRole("dialog")).toContainText("原回覆");
  await expect(page.getByRole("dialog")).toContainText("攝影師備註");
  await expect(page.locator("body")).not.toHaveAttribute("data-confirm");
  await page.getByRole("button",{name:"保存客戶回覆"}).click();
  await expect(page.locator("body")).toHaveAttribute("data-confirm", "checked");
  await menu(page, /查看已保存的客戶回覆/);
  await page.getByRole("button",{name:/撤銷最近一次匯入/}).click();
  await expect(page.locator("body")).toHaveAttribute("data-undo", "batch");
  await expect(page.getByRole("dialog")).toContainText("已撤銷最近一次匯入");
});

test("secondary display uses backing pixels at DPR 2", async ({browser})=>{
  const page=await browser.newPage({deviceScaleFactor:2});
  try {
    await installCadrisTauriMock(page);
    await page.goto("/?window=secondary");
    await page.getByRole("heading",{name:"Cadris 雙螢幕預覽"}).waitFor();
    await page.evaluate(()=>{
      const c=document.createElement("canvas"); c.width=1600; c.height=1200;
      window.dispatchEvent(new CustomEvent("cadris-secondary-sync",{detail:{
        root:"/library",name:"one.JPG",relativePath:"one.JPG",previewUrl:c.toDataURL(),zoomMode:"fit",theme:"midnight",decision:"keep",rating:5,colorLabel:"blue"
      }}));
    });
    await page.getByRole("button",{name:"1:1 細節"}).click();
    await expect.poll(()=>page.locator(".secondary-image").evaluate(e=>e.getBoundingClientRect().width * devicePixelRatio)).toBe(1600);
  } finally {await page.close();}
});
