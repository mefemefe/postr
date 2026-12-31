import { expect, Page, test } from "@playwright/test";
import type { ApiRequest } from "../src/lib/types";
import { getMockCalls, installTauriMock } from "./tauri-mock";

function makeRequest(overrides: Partial<ApiRequest> = {}): ApiRequest {
  return {
    version: 1,
    id: "req-1",
    name: "Get users",
    method: "GET",
    url: "https://api.example.com/users",
    params: [],
    headers: [],
    body: { kind: "none", content: "", fields: [], multipartFields: [] },
    auth: { kind: "none", token: "", username: "", password: "" },
    ...overrides,
  };
}

//Constants-Locators
export const methodSelector = (page: Page) => page.getByLabel("Method");
export const URLBar = (page: Page) => page.getByLabel("URL");

// TESTS
test("boots in scratch mode when no requests exist", async ({ page }) => {
  await installTauriMock(page);
  await page.goto("/");

  await expect(page.getByText("No saved requests yet.")).toBeVisible();
  await expect(page.getByText(/Scratch request/)).toBeVisible();
  await expect(URLBar(page)).toBeFocused();
});

test("sends a request, displays pretty response, and records history", async ({ page }) => {
  await installTauriMock(page, {
    sendResponse: {
      status: 201,
      headers: [{ key: "x-request-id", value: "abc-123", enabled: true }],
      durationMs: 84,
      sizeBytes: 24,
      bodyText: '{"id":1,"created":true}',
      bodyBase64: null,
      contentType: "application/json",
      tooLarge: false,
    },
  });
  await page.goto("/");

  await methodSelector(page).selectOption("POST");
  await URLBar(page).fill("https://api.example.com/users");
  await page.getByRole("button", { name: "Send ▸" }).click();

  await expect(page.locator(".response .status")).toHaveText("201");
  await expect(page.locator(".response .body")).toContainText('"created": true');

  // Toggle raw JSON view
  await page.getByRole("button", { name: "Raw" }).click();
  await expect(page.locator(".response .body")).toHaveText('{"id":1,"created":true}');

  // Expand response headers
  await page.getByText("Response headers (1)").click();
  await expect(page.getByText("abc-123")).toBeVisible();

  // Verify history entry appears and can be cleared
  await page.getByRole("button", { name: /History/ }).click();
  await expect(page.locator(".sidebar .item")).toHaveCount(1);
  await expect(page.locator(".sidebar .item")).toContainText("POST");
  await expect(page.locator(".sidebar .item")).toContainText("201");

  await page.getByRole("button", { name: "Clear history" }).click();
  await page.getByRole("button", { name: "Clear", exact: true }).click();
  await expect(page.getByText(/Nothing sent yet/)).toBeVisible();
});

test("shows an error box when send_request fails", async ({ page }) => {
  await installTauriMock(page, {
    sendError: "connection refused",
  });
  await page.goto("/");

  await URLBar(page).fill("http://127.0.0.1:9999/nope");
  await page.getByRole("button", { name: "Send ▸" }).click();

  await expect(page.getByText("Request failed")).toBeVisible();
  await expect(page.getByText("connection refused")).toBeVisible();
});

test("cancels an in-flight send without showing an error", async ({ page }) => {
  await installTauriMock(page, { hangSend: true });
  await page.goto("/");

  await URLBar(page).fill("https://api.example.com/slow");
  await page.getByRole("button", { name: "Send ▸" }).click();

  const cancel = page.getByRole("button", { name: "Cancel" });
  await expect(cancel).toBeVisible();
  await cancel.click();

  await expect(page.getByRole("button", { name: "Send ▸" })).toBeVisible();
  await expect(page.getByText("Request failed")).toHaveCount(0);
  await expect(page.getByText("Send a request to see the response here.")).toBeVisible();

  // Esc is the keyboard path to the same cancellation.
  await page.getByRole("button", { name: "Send ▸" }).click();
  await expect(cancel).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Send ▸" })).toBeVisible();
  await expect(page.getByText("Request failed")).toHaveCount(0);

  const calls = await getMockCalls(page);
  const sendCalls = calls.filter((c) => c.cmd === "send_request");
  const cancelCalls = calls.filter((c) => c.cmd === "cancel_send");
  expect(sendCalls).toHaveLength(2);
  expect(cancelCalls).toHaveLength(2);
  expect(cancelCalls[0]?.args.sendId).toBe(sendCalls[0]?.args.sendId);
  expect(cancelCalls[1]?.args.sendId).toBe(sendCalls[1]?.args.sendId);
});

test("saves a scratch request, switches between requests, and deletes", async ({ page }) => {
  const existing = makeRequest({
    id: "existing-1",
    name: "Health check",
    method: "GET",
    url: "https://api.example.com/health",
  });
  const scratch = makeRequest({
    id: "scratch-1",
    name: "",
    method: "POST",
    url: "https://api.example.com/orders",
  });
  await installTauriMock(page, { requests: [existing], scratch });
  await page.goto("/");

  // App boots onto the existing request
  await expect(URLBar(page)).toHaveValue("https://api.example.com/health");

  // Start a new scratch request and save it
  await page.getByTitle("New request").click();
  await methodSelector(page).selectOption("POST");
  await URLBar(page).fill("https://api.example.com/orders");
  await page.getByRole("button", { name: "Save as…" }).click();

  const saveDialog = page.locator("form.modal");
  await expect(saveDialog).toBeVisible();
  await saveDialog.getByLabel("Name").fill("Create order");
  await saveDialog.getByRole("button", { name: "Save request" }).click();

  await expect(page.locator(".sidebar .item", { hasText: "Create order" })).toBeVisible();

  // Switch back to existing request
  await page.locator(".sidebar .open", { hasText: "Health check" }).click();
  await expect(URLBar(page)).toHaveValue("https://api.example.com/health");

  // Delete "Create order" via inline confirmation
  await page.getByLabel("Delete Create order").click();
  await page.locator(".confirm").getByRole("button", { name: "Delete" }).click();
  await expect(page.locator(".sidebar .item", { hasText: "Create order" })).toHaveCount(0);
});

test("adds and saves variables through the modal", async ({ page }) => {
  await installTauriMock(page, {
    variables: [{ key: "baseUrl", value: "https://api.example.com", secret: false }],
  });
  await page.goto("/");

  await page.getByRole("button", { name: "Variables…" }).click();
  await page.getByRole("button", { name: "+ Add variable" }).click();

  const keys = page.getByLabel("Variable key");
  const values = page.getByLabel("Variable value");
  await keys.nth(1).fill("token");
  await values.nth(1).fill("secret-123");

  // Flagging it secret masks the value; Show/Hide toggles the masking.
  await page.getByLabel("Secret variable").nth(1).check();
  await expect(values.nth(1)).toHaveAttribute("type", "password");
  await page.getByRole("button", { name: "Show variable value" }).click();
  await expect(values.nth(1)).toHaveAttribute("type", "text");
  await page.getByRole("button", { name: "Hide variable value" }).click();
  await expect(values.nth(1)).toHaveAttribute("type", "password");

  await page.getByRole("button", { name: "Save variables" }).click();

  const calls = await getMockCalls(page);
  const saveCall = calls.find((c) => c.cmd === "save_variables");
  expect(saveCall?.args).toEqual({
    variables: [
      { key: "baseUrl", value: "https://api.example.com", secret: false },
      { key: "token", value: "secret-123", secret: true },
    ],
  });

  // Reopening shows the persisted values, with the secret masked again
  await page.getByRole("button", { name: "Variables…" }).click();
  await expect(page.getByLabel("Variable key").nth(1)).toHaveValue("token");
  await expect(page.getByLabel("Variable value").nth(1)).toHaveValue("secret-123");
  await expect(page.getByLabel("Variable value").nth(1)).toHaveAttribute("type", "password");
  await expect(page.getByLabel("Variable value").nth(0)).toHaveAttribute("type", "text");
});

test("edits a JSON body in CodeMirror and autosaves it", async ({ page }) => {
  const scratch = makeRequest({
    id: "scratch-body",
    name: "",
    method: "POST",
    url: "https://api.example.com/users",
    body: {
      kind: "json",
      content: '{"enabled":true}',
      fields: [],
      multipartFields: [],
    },
  });
  await installTauriMock(page, { scratch });
  await page.goto("/");

  await page.getByRole("button", { name: /^Body/ }).click();
  const editor = page.getByLabel("JSON body");
  await expect(page.locator(".cm-editor")).toBeVisible();
  await expect(editor).toContainText('"enabled"');
  await expect(editor).toContainText("true");

  await page.getByRole("button", { name: "Format JSON" }).click();
  await expect(editor).toContainText('"enabled": true');

  await editor.click();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText('{"enabled":false}');

  await expect
    .poll(async () => {
      const calls = await getMockCalls(page);
      return calls.some(
        (c) =>
          c.cmd === "save_scratch" &&
          (c.args.request as ApiRequest).body.content === '{"enabled":false}',
      );
    })
    .toBeTruthy();
});

test("flags invalid JSON in CodeMirror without flagging an empty body", async ({ page }) => {
  await installTauriMock(page);
  await page.goto("/");

  await page.getByRole("button", { name: /^Body/ }).click();
  await page.getByRole("button", { name: "JSON", exact: true }).click();

  const editor = page.getByLabel("JSON body");
  await expect(editor).toBeVisible();
  // Past the linter's initial delay: empty is a starting point, not an error.
  await page.waitForTimeout(1000);
  await expect(page.locator(".cm-lintRange-error")).toHaveCount(0);

  await editor.click();
  await page.keyboard.insertText('{"enabled":}');
  await expect(page.locator(".cm-lintRange-error")).toHaveCount(1);

  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText('{"enabled":true}');
  await expect(page.locator(".cm-lintRange-error")).toHaveCount(0);
});

test("imports a curl command into the editor", async ({ page }) => {
  await installTauriMock(page, {
    parseCurlResult: makeRequest({
      id: "curl-parsed",
      name: "",
      method: "PUT",
      url: "https://api.example.com/items/42",
    }),
  });
  await page.goto("/");

  await page.getByRole("button", { name: "Import curl…" }).click();
  await page
    .locator("textarea.command")
    .fill("curl -X PUT 'https://api.example.com/items/42'");
  await page.getByRole("button", { name: "Import request" }).click();

  await expect(methodSelector(page)).toHaveValue("PUT");
  await expect(URLBar(page)).toHaveValue("https://api.example.com/items/42");
});
