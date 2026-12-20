import { readFileSync } from "node:fs";
import { test, expect } from "@playwright/test";

// Use the shipping HTML and JS. Rust unit tests check the other half of the
// boundary, including escaping embedded JSON and joining IDs to the manifest.
const source = readFileSync("src-tauri/src/core/proofing.rs", "utf8");
const template = source.slice(source.indexOf("<!DOCTYPE html>"), source.indexOf("</html>") + 7)
  .replaceAll("{{", "{").replaceAll("}}", "}").replace("{safe_title}", "Proof");

test("offline proof isolates packs and returns removed flags and empty notes", async ({ page }) => {
  const host = "https://offline.invalid";
  await page.route(host + "/**", route => {
    const packId = new URL(route.request().url()).pathname.slice(1);
    const data = { title: "Proof", packId, items: [{ id: 1, name: "婚禮.jpg", relativePath: "1",
      src: "data:image/gif;base64,R0lGODlhAQABAAD/ACwAAAAAAQABAAACADs=" }] };
    return route.fulfill({ contentType: "text/html", body: template.replace("{safe_json}", JSON.stringify(data)) });
  });
  await page.goto(host + "/first");
  const card = page.getByRole("article");
  await card.getByText("精選", { exact: true }).click();
  await card.getByRole("textbox").fill("調整曝光");
  await page.goto(host + "/second");
  await expect(card.getByRole("textbox")).toHaveValue("");
  await page.goto(host + "/first");
  await expect(card.getByRole("textbox")).toHaveValue("調整曝光");
  await card.getByText(/✓ 已精選/).click();
  await card.getByRole("textbox").fill("");
  const [download] = await Promise.all([
    page.waitForEvent("download"), page.getByRole("button", { name: /下載挑片清單/ }).click(),
  ]);
  const feedback = JSON.parse(readFileSync(await download.path(), "utf8"));
  expect(feedback.packId).toBe("first");
  expect(feedback.decisions).toEqual([{ relativePath: "1", decision: "unreviewed", rating: 0, note: "" }]);
});
