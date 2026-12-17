import { expect, test } from "@playwright/test";
import { installCadrisTauriMock, mockBackupCard } from "./mockTauri";

test.beforeEach(async ({ page }) => {
  await installCadrisTauriMock(page);
});

test("isolates culling and card backup into separate full-page workspaces with keyboard switching", async ({ page }) => {
  await page.goto("/");

  const switcher = page.getByRole("tablist", { name: "工作區切換" });
  const cullTab = switcher.getByRole("tab", { name: "選片" });
  const ingestTab = switcher.getByRole("tab", { name: "備份" });

  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(ingestTab).toHaveAttribute("aria-selected", "false");

  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator(".card").first().waitFor();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();

  await ingestTab.click();
  await expect(ingestTab).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("heading", { name: "記憶卡備份工作區" })).toBeVisible();

  await expect(page.getByRole("group", { name: "指令分類" })).toHaveCount(0);
  await expect(page.locator(".card")).toHaveCount(0);
  await expect(page.locator(".bottom-dock")).toHaveCount(0);

  await page.keyboard.press("x");
  await page.keyboard.press("5");

  expect(await page.evaluate(() => {
    const { ratingWrites, decisionWrites } = (window as unknown as {
      __CADRIS_TEST__: { ratingWrites: unknown[]; decisionWrites: unknown[] };
    }).__CADRIS_TEST__;
    return [ratingWrites.length, decisionWrites.length];
  })).toEqual([0, 0]);
  await page.keyboard.press("Control+k");
  const palette = page.getByRole("dialog", { name: "命令面板" });
  await palette.getByRole("combobox", { name: "搜尋指令" }).fill("xmp");
  await expect(palette.getByText(/寫入同目錄|匯出 Lightroom XMP/)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);

  await page.keyboard.press("Control+1");
  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".card").first()).toBeVisible();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();
  await expect(page.locator(".card").first()).not.toHaveClass(/reject/);

  await page.keyboard.press("Control+2");
  await expect(ingestTab).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("heading", { name: "記憶卡備份工作區" })).toBeVisible();
});

test("restores a scrolled gallery and reattaches resize tracking after workspace navigation", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      const result = await invoke(cmd, args);
      if (cmd !== "scan_library") return result;
      const [base] = result as Record<string, unknown>[];
      return Array.from({ length: 300 }, (_, i) => {
        const name = `frame-${i}.JPG`;
        return { ...base, name, relativePath: name, path: `/library/${name}` };
      });
    };
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const viewport = page.locator(".grid-viewport");
  await viewport.evaluate(el => { el.scrollTop = 1400; });
  await expect.poll(() => viewport.evaluate(el => el.scrollTop)).toBe(1400);
  const tabs = page.getByRole("tablist", { name: "工作區切換" });
  await tabs.getByRole("tab", { name: "選片" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(tabs.getByRole("tab", { name: "備份" })).toBeFocused();
  await expect(viewport).toHaveCount(0);
  await page.setViewportSize({ width: 960, height: 640 });
  await page.keyboard.press("ArrowLeft");
  await expect.poll(() => viewport.evaluate(el => el.scrollTop)).toBe(1400);
  const visible = () => page.locator(".photo-hit").evaluateAll(els => els.some(el => {
    const r = el.getBoundingClientRect();
    return r.top > 80 && r.bottom < window.innerHeight;
  }));
  await expect.poll(visible).toBe(true);
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect.poll(visible).toBe(true);
});

test("filters and links a card selection, previews the actual copy and requires partial eject confirmation", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto("/");
  await mockBackupCard(page);
  await page.getByRole("tab", { name: "備份" }).click();
  const left = page.getByRole("region", { name: "來源", exact: true });
  const right = page.getByRole("region", { name: "目的地", exact: true });
  await right.getByText("選擇資料夾", { exact: true }).click();
  await left.getByRole("button", { name: "OLD" }).click();
  await page.getByText("2026-12-17 (4)").click();
  await expect(left.getByRole("button", { name: "OLD" })).toHaveCount(0);
  await expect(right.getByText("Archive")).toHaveCount(0);
  await right.getByText(/顯示全部既有資料夾/).click();
  await expect(right.getByText("Archive")).toBeVisible();
  await right.getByText("新建資料夾").click();
  await right.getByLabel("新資料夾名稱").fill("Session");
  await right.getByRole("button", { name: "建立", exact: true }).click();
  await expect(right.getByText("設為目的地")).toBeVisible();
  await right.getByRole("button", { name: "/Backup" }).click();
  const folder = left.getByLabel("選取資料夾 DCIM");
  await folder.uncheck();
  await expect(page.getByText(/已選 0 檔/)).toBeVisible();
  await folder.check();
  await left.getByRole("button", { name: "DCIM" }).click();
  await left.getByLabel("選取 A.ARW").uncheck();
  await expect(left.getByLabel("選取 A.JPG")).not.toBeChecked();
  await expect(left.getByLabel("選取 A.XMP")).not.toBeChecked();
  await left.getByText("全部已選卡").click();
  await expect(folder).toHaveJSProperty("indeterminate", true);
  await left.getByRole("button", { name: "DCIM" }).click();
  await page.getByText("備份規則", { exact: true }).click();
  const drawer = page.getByRole("dialog", { name: "備份規則與進階設定" });
  await expect(drawer.getByText("工作流預設集")).toBeVisible();
  await expect(drawer.getByRole("checkbox", { name: /自動退卡/ })).toBeDisabled();
  await page.keyboard.press("Control+1");
  await expect(drawer).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
  await expect(right.getByText("待寫入 1 檔")).toBeVisible();
  await right.getByRole("button", { name: "2026-12-17" }).click();
  await expect(right.getByText("待寫入", { exact: true })).toBeVisible();
  await expect(right.getByText("B.JPG", { exact: true })).toBeVisible();
  await expect(page.locator("body")).not.toHaveAttribute("data-thumb", "requested");
  await expect.poll(() => page.locator(".backup-pane").evaluateAll(panes =>
    panes.every(p => p.scrollHeight <= p.clientHeight && p.scrollWidth <= p.clientWidth))).toBe(true);
  await page.getByRole("button", { name: "縮圖", exact: true }).click();
  await expect(page.locator("body")).toHaveAttribute("data-thumb", "requested");
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollHeight <= innerHeight)).toBe(true);
  await page.getByRole("button", { name: /開始備份（1 檔）/ }).click();
  await expect(left.getByLabel("選取 B.JPG")).toBeDisabled();
  await expect(page.getByText("安全取消")).toBeVisible();
  await expect(page.getByText("今日", { exact: true })).toBeDisabled();
  await page.evaluate(() => window.dispatchEvent(new Event("finish-backup")));
  await expect(right.getByText("磁碟已有")).toBeVisible();
  await expect(right.getByText(/待寫入/)).toHaveCount(0);
  await page.getByText("本次結果與報表").click();
  await page.getByRole("button", { name: /部分備份：尚有 4 檔留於卡內，切勿格式化/ }).click();
  await expect(page.locator("body")).not.toHaveAttribute("data-ejected", "vol:a");
  await page.getByText("確認退出部分備份記憶卡").click();
  await expect(page.locator("body")).toHaveAttribute("data-ejected", "vol:a");
});

test("keeps disabled sidecars paired and stops a mismatched backup preview", async ({ page }) => {
  await page.goto("/");
  await mockBackupCard(page);
  await page.getByRole("tab", { name: "備份" }).click();
  await page.getByText("選擇資料夾", { exact: true }).click();
  const rules = page.getByText("備份規則", { exact: true });
  const sidecars = page.getByRole("checkbox", { name: /一併備份附屬檔/ });
  await rules.click();
  await sidecars.uncheck();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "DCIM" }).click();
  await page.getByLabel("選取 A.JPG").uncheck();
  await rules.click();
  await sidecars.check();
  await page.keyboard.press("Escape");
  await expect(page.getByLabel("選取 A.XMP")).not.toBeChecked();
  await expect(page.getByRole("button", { name: /開始備份（2 檔）/ })).toBeEnabled();
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (name: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (name, args) => {
      const value = await invoke(name, args);
      return name === "preview_ingest_plan" ? { ...(value as object), totalConsidered: 99 } : value;
    };
  });
  await page.getByLabel("重新整理目的地").click();
  await expect(page.getByText(/預覽與勾選數量不一致/)).toBeVisible();
  await expect(page.getByRole("button", { name: /開始備份/ })).toBeDisabled();
});
