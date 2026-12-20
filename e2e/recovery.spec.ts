import { expect, test } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

test.beforeEach(async ({ page }) => {
  await installCadrisTauriMock(page);
  await page.setViewportSize({ width: 960, height: 640 });
});

test("checks once per main window launch and installs only after explicit consent", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("mock-update", "signed"));
  await page.goto("/");
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1", { timeout: 15000 });
  const modal = page.getByRole("dialog", { name: "有新版本可用" });
  await expect(modal).toBeVisible();
  await expect(modal).toContainText("v1.0.0");
  await expect(page.locator("body")).not.toHaveAttribute("data-installed", "true");
  await page.keyboard.press("Escape");
  await expect(modal).toHaveCount(0);
  await page.getByRole("tab", { name: "備份" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1");
  await page.reload();
  await modal.getByRole("button", { name: "立即更新" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-installed", "true");
  await expect(modal).toHaveCount(0);
});

test("offline launch is quiet and unsigned clients get a download link on the next launch", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => localStorage.setItem("mock-update", "offline"));
  await page.reload();
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1");
  await expect(page.getByText("離線測試")).toHaveCount(0);
  await expect(page.getByRole("dialog", { name: "有新版本可用" })).toHaveCount(0);
  await page.evaluate(() => localStorage.setItem("mock-update", "unsigned"));
  await page.reload();
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1", { timeout: 15000 });
  const modal = page.getByRole("dialog", { name: "有新版本可用" });
  await expect(modal.getByRole("button", { name: "前往下載" })).toBeVisible();
  await expect(modal.getByRole("button", { name: "立即更新" })).toHaveCount(0);
  await modal.getByText("稍後再說").click();
  await expect(modal).toHaveCount(0);
});

test("defers an update until the pending backup dialog closes", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("mock-update", "deferred"));
  await page.goto("/");
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1");
  await page.getByRole("tab", { name: "備份" }).click();
  await page.getByRole("button", { name: "未完成批次（0）" }).click();
  const pending = page.getByRole("dialog", { name: "未完成批次" });
  await expect(pending).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event("release-response")));
  await expect(page.locator("body")).toHaveAttribute("data-update-responded", "true");
  const update = page.getByRole("dialog", { name: "有新版本可用" });
  await expect(update).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(pending).toHaveCount(0);
  await expect(update).toBeVisible();
  await expect(page.locator("body")).toHaveAttribute("data-update-checks", "1");
});

test("recovery compares both drives, blocks conflicts, and requires the latest checked batch", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    const host = window as unknown as { __TAURI_INTERNALS__: { invoke: (name: string, args?: Record<string, unknown>) => Promise<unknown> } };
    const api = host.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    let done = false;
    let attempt = 0;
    api.invoke = async (name, args = {}) => {
      if (name === "list_pending_ingests") return done ? [] : [{ jobId: "ingest-restart", sources: ["CARD A", "CARD B"],
        primaryDestination: "/WorkSSD", createdAt: 1797429600, totalFiles: 3, excluded: 1, error: null }];
      if (name === "preview_ingest_recovery") {
        const conflict = ++attempt === 1;
        const targets = ["primary", "secondary"].map((role, index) => ({
          space: { role, path: index ? "/Mirror" : "/WorkSSD", sufficient: true,
            availableBytes: 500000000, requiredBytes: index ? 2000 : 0, error: null },
          verified: index ? 1 : 3, pending: index ? (conflict ? 1 : 2) : 0, conflicts: index && conflict ? 1 : 0,
          rows: ["ARW", "JPG", "XMP"].map((ext, i) => ({
            target: "2026-12-17/IMG_0041." + ext, source: "CARD A / DSC0009." + ext,
            size: 1000, status: !index || !i ? "verified" : i === 1 && conflict ? "conflict" : "failed",
          })),
        }));
        return { jobId: args.jobId, token: "preview-" + attempt, targets, canResume: !conflict };
      }
      if (name === "resume_ingest_job") {
        if (args.jobId !== "ingest-restart" || args.token !== "preview-2") throw Error("wrong plan");
        done = true;
        return { jobId: args.jobId, primaryDestination: "/WorkSSD", secondaryDestination: "/Mirror",
          cards: [], destinations: [], elapsedMs: 100, averageSpeedBps: 1000, verifiedFiles: 3, totalFiles: 3, copiedFiles: 3,
          failedEntries: [], warnings: [], cancelled: false, partialVerifiedSources: {}, safeToEjectSources: [],
          autoEjectedSources: [], skippedLedger: 0, skippedDualSlot: 0, verifyMode: "readBack" };
      }
      if (name === "list_ingest_directory_entries") return { entries: [], exists: true, availableBytes: 500000000 };
      return invoke(name, args);
    };
  });
  await page.getByRole("tab", { name: "備份" }).click();
  const entry = page.getByRole("button", { name: "未完成批次（1）" });
  await entry.click();
  const modal = page.getByRole("dialog", { name: "未完成批次" });
  await modal.getByText("忘記批次").click();
  await modal.getByText("取消", { exact: true }).click();
  await modal.getByText("檢查副本").click();
  const resume = modal.getByText("確認續傳");
  await expect(resume).toBeDisabled();
  await expect(modal.getByText("內容衝突")).toBeVisible();
  await expect(modal.getByText(/切勿格式化/)).toBeVisible();
  await modal.getByRole("button", { name: "重新檢查" }).click();
  await expect(resume).toBeEnabled();
  await expect(modal.getByRole("region", { name: "主目的地" }).getByText("已核實 3", { exact: true })).toBeVisible();
  await expect(modal.getByRole("region", { name: "副目的地" }).getByText("先前失敗")).toHaveCount(2);
  await expect.poll(() => modal.evaluate(el => el.clientHeight >= el.scrollHeight && el.clientWidth >= el.scrollWidth)).toBe(true);
  await expect(modal.getByText(/需 0 B/)).toBeVisible();
  await resume.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "本次結果與報表" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "未完成批次（0）" })).toBeVisible();
});
