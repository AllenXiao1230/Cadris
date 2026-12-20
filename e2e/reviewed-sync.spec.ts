import { test, expect, type Page } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

async function setup(page: Page, platform: string, cleanup = false) {
  await installCadrisTauriMock(page);
  await page.addInitScript(value => Object.defineProperty(navigator, "platform", { value }), platform);
  await page.goto("/");
  await page.evaluate(({ cleanup, platform }) => {
    type Data = Record<string, unknown>;
    const { __TAURI_INTERNALS__: api } = window as unknown as {
      __TAURI_INTERNALS__: { invoke: (name: string, args?: Data) => Promise<unknown> };
    };
    const invoke = api.invoke;
    let calls = 0;
    api.invoke = async (name, args = {}) => {
      if (name === "scan_library" && !cleanup) {
        const photos = await invoke(name, args) as Data[];
        return photos.map((p, i) => ({ ...p, decision: ["unreviewed", "keep", "reject"][i] }));
      }
      if (name === "native_sync_status") {
        return { available: platform === "MacIntel", hasShortcuts: cleanup && !calls, pending: 0, issues: [] };
      }
      if (name === "sync_reviewed_items") {
        document.body.dataset.sync = JSON.stringify(args);
        calls++;
        if (platform === "MacIntel" && calls === 1) {
          return { synced: 1, failed: 1, removed: 0, issues: ["two.RAF · 無法寫入 Finder 標籤"] };
        }
        return { synced: cleanup ? 0 : 2, failed: 0, removed: cleanup ? 2 : 0, issues: [] };
      }
      if (name === "open_reviewed_folder") {
        document.body.dataset.folder = String(args.root);
        return;
      }
      return invoke(name, args);
    };
  }, { cleanup, platform });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
}

const menu = (page: Page) => page.getByRole("button", { name: "交付", exact: true }).click();

test("Explorer sync uses the full library, skips rated-only photos and opens the shortcut folder", async ({ page }) => {
  await setup(page, "Win32");
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByLabel("搜尋", { exact: true }).fill("JPG");
  await expect(page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option")).toHaveCount(2);
  await menu(page);
  await page.getByRole("menuitem", { name: /同步已審項目到檔案總管/ }).click();
  const modal = page.getByRole("dialog", { name: /檔案總管/ });
  await expect(modal).toContainText("保留 1 張 · 淘汰 1 張");
  await expect(modal).toContainText("原檔不變");
  await modal.getByText("開始同步").click();
  await expect(modal).toContainText("已同步 2 張");
  await expect(modal.getByRole("status")).toBeFocused();
  expect(JSON.parse((await page.locator("body").getAttribute("data-sync"))!)).toEqual({ root: "/library", keep: 1, reject: 1, token: "preview" });
  await modal.getByText("開啟捷徑資料夾").click();
  await expect(page.locator("body")).toHaveAttribute("data-folder", "/library");
});

test("Finder sync reports individual failures and retries from delivery settings", async ({ page }) => {
  await setup(page, "MacIntel");
  await page.getByRole("button", { name: "設定", exact: true }).click();
  await page.getByRole("button", { name: "交付與匯出", exact: true }).click();
  await page.getByRole("button", { name: /同步已審項目到 Finder/ }).click();
  const modal = page.getByRole("dialog", { name: /Finder/ });
  await modal.getByText("開始同步").click();
  await expect(modal).toContainText("two.RAF · 無法寫入 Finder 標籤");
  await modal.getByText("重試").click();
  await expect(modal).toContainText("同步完成");
  await expect(modal.getByText("開啟捷徑資料夾")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(modal).toHaveCount(0);
});

test("clearing the last flag requires explicit confirmation to prune shortcuts", async ({ page }) => {
  await setup(page, "Win32", true);
  await menu(page);
  const item = page.getByRole("menuitem", { name: /同步已審項目到檔案總管/ });
  await item.click();
  const modal = page.getByRole("dialog", { name: /檔案總管/ });
  await expect(modal).toContainText("圖庫目前沒有已審照片");
  await expect(page.locator("body")).not.toHaveAttribute("data-sync");
  await modal.getByText("清除舊捷徑").click();
  await expect(modal).toContainText("已移除 2 個舊捷徑");
  await modal.getByText("關閉").click();
  await menu(page);
  await expect(item).toBeDisabled();
});
