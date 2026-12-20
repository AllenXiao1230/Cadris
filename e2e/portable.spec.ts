import { test, expect, type Page } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

const openLibrary = (page: Page) => page.getByRole("button", { name: "開啟照片資料夾" }).click();
const handoff = (page: Page) => page.getByRole("button", { name: "關閉圖庫並準備交接" }).click();
const banner = (page: Page) => page.getByRole("region", { name: "續接上次審片位置" });

test.beforeEach(async ({ page }) => {
  await installCadrisTauriMock(page);
  await page.setViewportSize({ width: 960, height: 640 });
  await page.addInitScript(() => {
    const { __TAURI_INTERNALS__: api } = window as unknown as { __TAURI_INTERNALS__: Record<string, unknown> };
    if (api) api.metadata = { currentWindow: { label: "main" } };
  });
  await page.goto("/");
  await page.evaluate(() => {
    type Data = Record<string, unknown>;
    const host = window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: Data) => Promise<unknown> } };
    const invoke = host.__TAURI_INTERNALS__.invoke;
    let session: Data | null = null;
    let writes = 0;
    host.__TAURI_INTERNALS__.invoke = async (name, args = {}) => {
      if (name === "scan_library") {
        const photos = await invoke(name, args) as Data[];
        return photos.map((p, i) => ({ ...p, photoId: (document.body.dataset.replace ? "replacement-" : "photo-") + i }));
      }
      if (name === "search_library") return ["one.JPG", "three.JPG"];
      if (name === "resume_review_session") return session;
      if (name === "update_review_session") {
        session = { ...args, id: "session", updatedAt: 1800000000, pausedAt: args.paused ? 1 : undefined,
          photoId: ["one.JPG","two.RAF","three.JPG"].includes(String(args.activePath))
            ? "photo-" + ["one.JPG","two.RAF","three.JPG"].indexOf(String(args.activePath)) : null };
        document.body.dataset.writes = String(++writes);
        return session;
      }
      if (name === "plugin:window|destroy") {
        document.body.dataset.destroyed = document.body.dataset.closed ?? "premature";
        return;
      }
      if (name === "close_library") {
        if (document.body.dataset.fail === "yes") throw Error("磁碟忙碌");
        document.body.dataset.closed = "yes";
        return invoke(name,args);
      }
      return invoke(name, args);
    };
  });
});

test("portable SSD saves the final view, preserves pending progress and restores a filtered loupe", async ({ page }) => {
  await openLibrary(page);
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByLabel("搜尋", { exact: true }).fill("JPG");
  await page.getByRole("combobox", { name: "排序" }).selectOption("name-desc");
  const items = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await expect(items).toHaveCount(2);
  await items.first().click();
  await page.keyboard.press("Space");
  await expect(page.getByRole("heading", { name: "three.JPG" })).toBeVisible();
  await handoff(page);
  const modal = page.getByRole("dialog", { name: "關閉圖庫並準備交接" });
  await modal.getByRole("textbox").fill("桌機");
  await modal.getByText("儲存並關閉").click();
  await expect(page.locator("body")).toHaveAttribute("data-closed", "yes");
  const writes = await page.locator("body").getAttribute("data-writes");
  await openLibrary(page);
  await expect(banner(page)).toContainText("桌機");
  await expect(page.getByText(/圖庫已關閉，請用系統/)).toHaveCount(0);
  await expect(banner(page)).toContainText("three.JPG");
  // Deliberately outlive the 1.2 s autosave delay while no choice has been made.
  await page.waitForTimeout(1600);
  await expect(page.locator("body")).toHaveAttribute("data-writes", writes!);
  await banner(page).getByText("接續原畫面").click();
  await expect(page.getByRole("heading", { name: "three.JPG" })).toBeVisible();
  await page.keyboard.press("g");
  await expect(page.getByLabel("搜尋", { exact: true })).toHaveValue("JPG");
  await expect(page.getByRole("combobox", { name: "排序" })).toHaveValue("name-desc");
  await expect(items).toHaveCount(2);
});

test("portable SSD leaves a failed handoff open, retries and continues with the next unreviewed image", async ({ page }) => {
  await openLibrary(page);
  await page.evaluate(() => { document.body.dataset.fail = "yes"; });
  await handoff(page);
  const modal = page.getByRole("dialog", { name: "關閉圖庫並準備交接" });
  await modal.getByText("儲存並關閉").click();
  await expect(modal.getByRole("alert")).toContainText("請勿拔除磁碟");
  await page.evaluate(() => { document.body.dataset.fail = "no"; });
  await modal.getByText("重試交接").click();
  await openLibrary(page);
  await banner(page).getByText("從下一張未審開始").click();
  await expect(banner(page)).toHaveCount(0);
  await page.keyboard.press("Space");
  await expect(page.getByRole("heading", { name: "three.JPG" })).toBeVisible();
});

test("portable SSD rejects a different photo ID at the same relative path", async ({ page }) => {
  await openLibrary(page);
  await handoff(page);
  await page.getByRole("button", { name: "儲存並關閉" }).click();
  await page.evaluate(() => { document.body.dataset.replace = "yes"; });
  await openLibrary(page);
  await expect(banner(page).getByRole("alert")).toContainText("原照片不在圖庫");
  await expect(banner(page).getByText("接續原畫面")).toHaveCount(0);
  await banner(page).getByText("從頭找未審").click();
  await expect(banner(page)).toHaveCount(0);
});

test("portable SSD handles window close only after saving and releasing the library", async ({ page }) => {
  await openLibrary(page);
  await expect(page.getByRole("button", { name: "關閉圖庫並準備交接" })).toBeEnabled();
  await page.evaluate(() => {
    const host = window as unknown as { __CADRIS_TEST__: { emit: (name: string, data: unknown) => void } };
    host.__CADRIS_TEST__.emit("tauri://close-requested", null);
  });
  await expect(page.locator("body")).toHaveAttribute("data-destroyed", "yes");
});
